//! Tela Início (`ui/pages/inicio.slint`): saudação, relógio, cartões com o resumo do dia e o rodapé com
//! as informações do terminal. Os botões da faixa navegam pelo próprio Slint (`home-action` no AppWindow);
//! aqui só ficam os números, recarregados ao abrir a tela e a cada 15 segundos enquanto ela está aberta.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use barerp_core::money::brl;
use barerp_db::{dashboard, kds, notas, tables, Db};
use chrono::{DateTime, Datelike, Local, Timelike, Utc};
use slint::{ComponentHandle, SharedString, Timer, TimerMode};

use crate::ctx::AppCtx;
use crate::{AppWindow, InicioStore, Page};

thread_local! {
    static TIMER: RefCell<Option<Timer>> = const { RefCell::new(None) };
}

/// Intervalo entre as leituras do banco com a tela aberta.
const REFRESH_EVERY: Duration = Duration::from_secs(15);
/// A partir de quantos minutos de espera o cartão da cozinha fica vermelho (o mesmo vermelho do KDS).
const KDS_LATE_MINUTES: i64 = 15;

pub fn bind(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let store = ui.global::<InicioStore>();
    store.set_terminal(terminal_name().into());
    store.on_shown({
        let ctx = ctx.clone();
        move || {
            if let Some(ui) = ctx.ui() {
                update_clock(&ui);
            }
            refresh(&ctx);
        }
    });

    // Relógio a cada segundo; números a cada 15 s, só com a tela Início aberta
    let last = Cell::new(None::<Instant>);
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), {
        let ctx = ctx.clone();
        move || {
            let Some(ui) = ctx.ui() else { return };
            if ui.get_page() != Page::Home {
                last.set(None);
                return;
            }
            update_clock(&ui);
            if last.get().is_none_or(|t| t.elapsed() >= REFRESH_EVERY) {
                last.set(Some(Instant::now()));
                refresh(&ctx);
            }
        }
    });
    TIMER.with(|t| *t.borrow_mut() = Some(timer));
}

/// Números do resumo do dia. Cada consulta vale sozinha: se uma falhar, o cartão dela mostra "—".
#[derive(Default)]
struct Summary {
    revenue: Option<(f64, i64)>,
    tables: Option<(usize, usize, f64)>,
    /// (unidades na fila, minutos do pedido mais antigo)
    kitchen: Option<(i64, Option<i64>)>,
    pending_notes: Option<usize>,
}

async fn load(db: Db) -> Summary {
    let day = barerp_core::business_day::today();
    let mut s = Summary::default();
    match dashboard::dashboard(&db, day).await {
        Ok(d) => s.revenue = Some((d.today_revenue, d.orders_completed_today)),
        Err(e) => tracing::warn!("início: vendas do dia: {e}"),
    }
    match tables::list_cards(&db).await {
        Ok(cards) => {
            // Mesas juntadas a outra não contam (a conta está na mesa principal)
            let active: Vec<_> = cards.iter().filter(|c| c.merged_into_table_id.is_none()).collect();
            let occupied: Vec<_> = active.iter().filter(|c| c.status != "AVAILABLE").collect();
            let open: f64 = occupied
                .iter()
                .filter(|c| c.order_id.is_some())
                .map(|c| (c.total.unwrap_or(0.0) - c.paid_amount.unwrap_or(0.0)).max(0.0))
                .sum();
            s.tables = Some((occupied.len(), active.len(), open));
        }
        Err(e) => tracing::warn!("início: mesas: {e}"),
    }
    match kds::queue(&db, None).await {
        Ok(items) => {
            // "Na fila" = ainda por fazer (pendente ou em preparo); os prontos já saíram da cozinha
            let waiting: Vec<_> = items.iter().filter(|i| i.kds_status == "PENDING" || i.kds_status == "PREPARING").collect();
            let units = waiting.iter().map(|i| i.quantity.max(1)).sum();
            let oldest = waiting.iter().map(|i| i.added_at.0).min().map(|at| (Utc::now() - at).num_minutes().max(0));
            s.kitchen = Some((units, oldest));
        }
        Err(e) => tracing::warn!("início: fila do KDS: {e}"),
    }
    match notas::listar_recebidas(&db, &notas::FiltroRecebidas::default()).await {
        Ok(list) => s.pending_notes = Some(list.notas.iter().filter(|n| n.status != "finalizada").count()),
        Err(e) => tracing::warn!("início: notas recebidas: {e}"),
    }
    s
}

fn refresh(ctx: &AppCtx) {
    let db = ctx.db.clone();
    let devices = ctx.server.as_ref().map_or(0, |srv| srv.devices().len());
    ctx.spawn(load(db), move |ui, s| {
        let store = ui.global::<InicioStore>();
        let dash = || SharedString::from("—");

        match s.revenue {
            Some((total, count)) => {
                store.set_sales_value(brl(total).into());
                store.set_sales_sub(plural(count, "venda", "vendas").into());
            }
            None => {
                store.set_sales_value(dash());
                store.set_sales_sub(SharedString::new());
            }
        }
        match s.tables {
            Some((occupied, total, open)) => {
                store.set_tables_value(format!("{occupied} de {total}").into());
                let sub = if occupied == 0 { "salão vazio".to_string() } else { format!("{} em aberto", brl(open)) };
                store.set_tables_sub(sub.into());
            }
            None => {
                store.set_tables_value(dash());
                store.set_tables_sub(SharedString::new());
            }
        }
        match s.kitchen {
            Some((units, oldest)) => {
                store.set_kds_value(plural(units, "item", "itens").into());
                let sub = match oldest {
                    None => "nada esperando".to_string(),
                    Some(0) => "mais antigo agora".to_string(),
                    Some(m) => format!("mais antigo há {m} min"),
                };
                store.set_kds_sub(sub.into());
                store.set_kds_late(oldest.is_some_and(|m| m >= KDS_LATE_MINUTES));
            }
            None => {
                store.set_kds_value(dash());
                store.set_kds_sub(SharedString::new());
                store.set_kds_late(false);
            }
        }
        match s.pending_notes {
            Some(n) => {
                store.set_notes_value(if n == 0 { "Nenhuma".into() } else { format!("{n} NF-e").into() });
                store.set_notes_sub(if n == 0 { "tudo recebido".into() } else { "de fornecedores".into() });
            }
            None => {
                store.set_notes_value(dash());
                store.set_notes_sub(SharedString::new());
            }
        }

        store.set_devices(devices as i32);
        store.set_backup_text(crate::pages::retaguarda::last_backup_at().map(backup_label).unwrap_or_default().into());
    });
}

fn update_clock(ui: &AppWindow) {
    let now = Local::now();
    let store = ui.global::<InicioStore>();
    let clock: SharedString = now.format("%H:%M").to_string().into();
    if store.get_clock() != clock {
        store.set_clock(clock);
        store.set_greeting(greeting(now.hour()).into());
        store.set_date_text(date_text(now).into());
    }
}

fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        _ => "Boa noite",
    }
}

const WEEKDAYS: [&str; 7] = ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"];
const MONTHS: [&str; 12] =
    ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

/// "sábado, 7 de novembro"
fn date_text(d: DateTime<Local>) -> String {
    format!(
        "{}, {} de {}",
        WEEKDAYS[d.weekday().num_days_from_monday() as usize],
        d.day(),
        MONTHS[d.month0() as usize]
    )
}

/// "hoje, 18:00", "ontem, 18:00" ou "05/11, 18:00"
fn backup_label(at: DateTime<Local>) -> String {
    let today = Local::now().date_naive();
    let day = at.date_naive();
    let when = if day == today {
        "hoje".to_string()
    } else if today.pred_opt() == Some(day) {
        "ontem".to_string()
    } else {
        at.format("%d/%m").to_string()
    };
    format!("{when}, {}", at.format("%H:%M"))
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Nome do computador (Windows: COMPUTERNAME) para o rodapé; vazio esconde o item.
fn terminal_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn saudacao_pela_hora() {
        assert_eq!(greeting(6), "Bom dia");
        assert_eq!(greeting(12), "Boa tarde");
        assert_eq!(greeting(18), "Boa noite");
        assert_eq!(greeting(2), "Boa noite");
    }

    #[test]
    fn data_por_extenso() {
        let d = Local.with_ymd_and_hms(2026, 11, 7, 21, 42, 0).unwrap();
        assert_eq!(date_text(d), "sábado, 7 de novembro");
    }

    #[test]
    fn plural_simples() {
        assert_eq!(plural(1, "venda", "vendas"), "1 venda");
        assert_eq!(plural(0, "item", "itens"), "0 itens");
    }
}
