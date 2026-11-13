//! Reforma Tributária do consumo na nota: quando o grupo de IBS/CBS entra e quanto vale em cada item.
//!
//! Regras da NT 2025.002-RTC v1.51 (NF-e modelo 55 e NFC-e modelo 65), citadas pelo código da regra de validação:
//!
//! - **UB12-10**: todo item leva o grupo de IBS/CBS. Regime normal (CRT 3) desde 03/08/2026; Simples (CRT 1 e 2) e
//!   MEI a partir de 04/01/2027.
//! - **UB18-10 / UB37-10 / UB56-10 / UB56-20**: alíquotas por ano de emissão (ver [`aliquotas_do_ano`]).
//! - **UB16-10**: a base é o valor do item menos o desconto e menos o ICMS destacado (IBS e CBS são "por fora").
//! - **UB26-20 / UB28-10**: CST com redução leva o percentual da tabela e a alíquota efetiva, com 4 casas.
//! - **UB35-10 e iguais**: valor = base × alíquota (efetiva, se houver redução), tolerância de R$ 0,01.
//! - **VB01-10**: o total do item soma IBS e CBS a partir de 2027 (em 2025 e 2026 não soma).
//! - **W34-20 / W35-10 / W60-10**: os totais da nota são a soma dos itens.
//!
//! O BarERP só liga o envio em [`inicio_envio`] (01/01/2027), em qualquer modo: até lá a emissão fica como
//! sempre foi, sem o grupo. O regime vem do CRT das Configurações Fiscais.
//!
//! O que este módulo ainda **não** monta, porque a API da Focus NFe não tinha os campos quando foi escrito
//! (12/11/2026): o leiaute próprio do Simples Nacional da NT 2026.005 (`cAtivSN`, `gTribSN`, `tpRegimeIBSCBS`).
//! Por isso, no modo automático, o Simples não envia nada; ver [`EnvioReforma`].

use barerp_conhecimento::{Base, Classificacao};
use barerp_core::pricing::round2;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use serde::Serialize;

use crate::error::FiscalError;
use crate::num::to_fixed;
use crate::payload::Modelo;

/// Classificação usada quando nem o grupo do produto nem a configuração informam outra: tributação integral.
pub const CLASSIFICACAO_PADRAO: &str = "000001";

/// CSTs que o emissor sabe montar: tributação integral, alíquota reduzida, isenção e imunidade/não incidência.
pub const CSTS_SUPORTADOS: &[&str] = &["000", "200", "400", "410"];

/// Texto da tabela oficial para as classificações que só existem em doação.
const DOACAO_EXIGIDA: &str = "Exige indicador de doação";

/// Quando enviar o grupo de IBS/CBS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EnvioReforma {
    /// A partir de [`inicio_envio`], o regime normal envia. Simples e MEI não enviam (o Simples tem leiaute
    /// próprio, que a Focus ainda não expõe; o MEI não informa o grupo).
    #[default]
    Automatico,
    /// A partir de [`inicio_envio`], envia os grupos do regime regular em qualquer regime, menos MEI. É a opção do
    /// Simples que escolheu recolher IBS e CBS pelo regime regular.
    Regular,
    /// Não envia.
    Nunca,
}

impl EnvioReforma {
    /// Valor gravado em `FiscalSettings.rtEnvio`. Desconhecido ou vazio vale automático.
    pub fn da_config(valor: &str) -> Self {
        match valor.trim().to_lowercase().as_str() {
            "regular" => EnvioReforma::Regular,
            "nunca" => EnvioReforma::Nunca,
            _ => EnvioReforma::Automatico,
        }
    }

    pub fn codigo(self) -> &'static str {
        match self {
            EnvioReforma::Automatico => "auto",
            EnvioReforma::Regular => "regular",
            EnvioReforma::Nunca => "nunca",
        }
    }
}

/// Configuração da reforma do estabelecimento.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConfigReforma {
    pub envio: EnvioReforma,
    /// cClassTrib dos itens cujo grupo tributário não informa um. Vazio vale [`CLASSIFICACAO_PADRAO`].
    pub classificacao_padrao: String,
    /// Alíquota da CBS (em %) para notas a partir de 2027. Depende de resolução do Senado, por isso é configurada.
    pub aliquota_cbs: Option<f64>,
}

/// Alíquotas cheias (em %) de um ano de emissão.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aliquotas {
    pub cbs: f64,
    pub ibs_uf: f64,
    pub ibs_mun: f64,
}

/// Primeiro dia em que o BarERP envia o grupo de IBS/CBS. Até lá a emissão fica como era antes da reforma.
///
/// Decisão do produto: começar com as alíquotas de 2027. A SEFAZ exige o grupo do regime normal desde 03/08/2026 e
/// do Simples e do MEI a partir de 04/01/2027 (UB12-10).
pub fn inicio_envio() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 1).expect("data válida")
}

/// Data de emissão no horário de Brasília, a mesma que vai na nota.
pub fn data_local(agora: DateTime<Utc>) -> NaiveDate {
    let brt = FixedOffset::west_opt(3 * 3600).expect("offset válido");
    agora.with_timezone(&brt).date_naive()
}

/// Decide se a nota leva o grupo de IBS/CBS.
pub fn deve_enviar(cfg: &ConfigReforma, crt: &str, data: NaiveDate) -> bool {
    let crt = crt.trim();
    // MEI não informa o grupo; antes de 2027 a emissão segue como antes da reforma
    if crt == "4" || data < inicio_envio() {
        return false;
    }
    match cfg.envio {
        EnvioReforma::Nunca => false,
        EnvioReforma::Regular => true,
        EnvioReforma::Automatico => crt == "3",
    }
}

/// Alíquotas do ano de emissão. `cbs_configurada` é a alíquota da CBS informada nas configurações.
///
/// - 2025 e 2026 (ano de teste): CBS 0,9%, IBS da UF 0,1%, IBS do Município 0%.
/// - 2027 e 2028: IBS 0,05% + 0,05%; a CBS é a vigente por lei, que precisa estar configurada.
/// - De 2029 em diante as alíquotas de referência ainda não foram publicadas.
pub fn aliquotas_do_ano(ano: i32, cbs_configurada: Option<f64>) -> Result<Aliquotas, FiscalError> {
    match ano {
        ..=2026 => Ok(Aliquotas { cbs: 0.9, ibs_uf: 0.1, ibs_mun: 0.0 }),
        2027 | 2028 => match cbs_configurada.filter(|a| a.is_finite() && *a > 0.0 && *a < 100.0) {
            Some(cbs) => Ok(Aliquotas { cbs, ibs_uf: 0.05, ibs_mun: 0.05 }),
            None => Err(FiscalError::validacao(
                "Informe a alíquota da CBS nas Configurações Fiscais (Reforma Tributária). \
                 A partir de 2027 a nota precisa destacar a CBS pela alíquota vigente.",
            )),
        },
        _ => Err(FiscalError::Validacao(format!(
            "As alíquotas de IBS e CBS de {ano} não estão neste sistema. Atualize o BarERP antes de emitir."
        ))),
    }
}

/// Campos de IBS/CBS de um item, com os nomes da API da Focus NFe.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ItemReforma {
    pub ibs_cbs_situacao_tributaria: String,
    pub ibs_cbs_classificacao_tributaria: String,
    /// indDoacao: "1" nas classificações de doação que exigem o indicador.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_cbs_indicacao_doacao: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_cbs_base_calculo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_uf_aliquota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_uf_percentual_reducao_aliquota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_uf_aliquota_efetiva: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_uf_valor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_mun_aliquota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_mun_percentual_reducao_aliquota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_mun_aliquota_efetiva: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_mun_valor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ibs_valor_total: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cbs_aliquota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cbs_percentual_reducao_aliquota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cbs_aliquota_efetiva: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cbs_valor: Option<String>,
    /// vItem: participação do item no total da nota.
    pub valor_total_item: String,
}

/// Totais de IBS/CBS da nota, com os nomes da API da Focus NFe.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TotaisReforma {
    pub ibs_cbs_base_calculo: String,
    pub ibs_uf_valor_total: String,
    pub ibs_mun_valor_total: String,
    pub ibs_valor_total: String,
    pub cbs_valor_total: String,
    /// vNFTot: soma do total dos itens.
    pub ibs_cbs_is_valor_total: String,
}

/// Valores calculados de um item (em reais), para somar nos totais.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ValoresItem {
    pub base: f64,
    pub ibs_uf: f64,
    pub ibs_mun: f64,
    pub cbs: f64,
    pub total_item: f64,
}

/// O que o cálculo precisa saber do item.
#[derive(Debug, Clone, Copy)]
pub struct EntradaItem<'a> {
    pub nome: &'a str,
    /// cClassTrib do item; vazio usa o padrão da configuração.
    pub classificacao: &'a str,
    /// Valor do item já com o desconto (vProd − vDesc).
    pub valor_liquido: f64,
    /// ICMS destacado no item (sai da base do IBS/CBS).
    pub icms: f64,
}

/// Alíquota efetiva depois da redução, com 4 casas (UB28-10).
fn efetiva(aliquota: f64, reducao: f64) -> f64 {
    let v = aliquota * (1.0 - reducao / 100.0);
    (v * 10_000.0).round() / 10_000.0
}

fn classificacao_do_item(cfg: &ConfigReforma, item: &EntradaItem<'_>, modelo: Modelo) -> Result<&'static Classificacao, FiscalError> {
    let padrao = cfg.classificacao_padrao.trim();
    let codigo = [item.classificacao.trim(), padrao, CLASSIFICACAO_PADRAO].into_iter().find(|c| !c.is_empty()).unwrap_or(CLASSIFICACAO_PADRAO);
    let erro = |motivo: &str| {
        FiscalError::Validacao(format!(
            "Classificação tributária do IBS/CBS {codigo} do produto \"{}\": {motivo} Corrija no grupo tributário ou nas Configurações Fiscais.",
            if item.nome.trim().is_empty() { "sem nome" } else { item.nome.trim() }
        ))
    };
    let c = Base::embutida().classificacao(codigo).ok_or_else(|| erro("o código não existe na tabela oficial."))?;
    let aceito = match modelo {
        Modelo::Nfce => c.nfce,
        Modelo::Nfe => c.nfe,
    };
    if !aceito {
        return Err(erro(match modelo {
            Modelo::Nfce => "o código não pode ser usado em NFC-e.",
            Modelo::Nfe => "o código não pode ser usado em NF-e.",
        }));
    }
    // Só os CSTs de uma venda comum. Os outros pedem grupos que este emissor não monta (monofasia, diferimento,
    // suspensão, alíquota fixa, transferência de crédito, ajustes) e sairiam rejeitados.
    let suportado = CSTS_SUPORTADOS.contains(&c.cst.as_str()) && !c.tributacao_regular && !c.estorno_credito;
    if !suportado {
        return Err(erro("o emissor ainda não monta os grupos que este código exige (só tributação integral, alíquota reduzida, isenção e não incidência)."));
    }
    Ok(c)
}

/// Calcula os campos de IBS/CBS de um item.
pub fn calcular_item(
    cfg: &ConfigReforma,
    aliquotas: Aliquotas,
    ano: i32,
    modelo: Modelo,
    item: &EntradaItem<'_>,
) -> Result<(ItemReforma, ValoresItem), FiscalError> {
    let c = classificacao_do_item(cfg, item, modelo)?;
    let liquido = round2(item.valor_liquido);
    let mut campos = ItemReforma {
        ibs_cbs_situacao_tributaria: c.cst.clone(),
        ibs_cbs_classificacao_tributaria: c.codigo.clone(),
        ibs_cbs_indicacao_doacao: (c.doacao == DOACAO_EXIGIDA).then(|| "1".to_string()),
        ..Default::default()
    };
    let mut v = ValoresItem::default();
    // CST sem grupo de tributação (410, por exemplo): só situação e classificação (UB13-20)
    if c.exige_tributacao {
        v.base = round2((liquido - item.icms).max(0.0));
        let tributo = |aliquota: f64, reducao: f64| -> (Option<String>, Option<String>, f64) {
            if c.reducao_aliquota {
                let ef = efetiva(aliquota, reducao);
                (Some(to_fixed(reducao, 4)), Some(to_fixed(ef, 4)), round2(v.base * ef / 100.0))
            } else {
                (None, None, round2(v.base * aliquota / 100.0))
            }
        };
        let (red_uf, ef_uf, ibs_uf) = tributo(aliquotas.ibs_uf, c.reducao_ibs);
        let (red_mun, ef_mun, ibs_mun) = tributo(aliquotas.ibs_mun, c.reducao_ibs);
        let (red_cbs, ef_cbs, cbs) = tributo(aliquotas.cbs, c.reducao_cbs);
        v.ibs_uf = ibs_uf;
        v.ibs_mun = ibs_mun;
        v.cbs = cbs;
        campos.ibs_cbs_base_calculo = Some(to_fixed(v.base, 2));
        campos.ibs_uf_aliquota = Some(to_fixed(aliquotas.ibs_uf, 4));
        campos.ibs_uf_percentual_reducao_aliquota = red_uf;
        campos.ibs_uf_aliquota_efetiva = ef_uf;
        campos.ibs_uf_valor = Some(to_fixed(ibs_uf, 2));
        campos.ibs_mun_aliquota = Some(to_fixed(aliquotas.ibs_mun, 4));
        campos.ibs_mun_percentual_reducao_aliquota = red_mun;
        campos.ibs_mun_aliquota_efetiva = ef_mun;
        campos.ibs_mun_valor = Some(to_fixed(ibs_mun, 2));
        campos.ibs_valor_total = Some(to_fixed(round2(ibs_uf + ibs_mun), 2));
        campos.cbs_aliquota = Some(to_fixed(aliquotas.cbs, 4));
        campos.cbs_percentual_reducao_aliquota = red_cbs;
        campos.cbs_aliquota_efetiva = ef_cbs;
        campos.cbs_valor = Some(to_fixed(cbs, 2));
    }
    // VB01-10: em 2025 e 2026 o total do item não soma IBS nem CBS
    v.total_item = if ano >= 2027 { round2(liquido + v.ibs_uf + v.ibs_mun + v.cbs) } else { liquido };
    campos.valor_total_item = to_fixed(v.total_item, 2);
    Ok((campos, v))
}

/// Totais da nota: soma dos valores já arredondados dos itens.
pub fn totalizar(itens: &[ValoresItem]) -> TotaisReforma {
    let soma = |f: fn(&ValoresItem) -> f64| round2(itens.iter().map(f).sum());
    let (ibs_uf, ibs_mun) = (soma(|v| v.ibs_uf), soma(|v| v.ibs_mun));
    TotaisReforma {
        ibs_cbs_base_calculo: to_fixed(soma(|v| v.base), 2),
        ibs_uf_valor_total: to_fixed(ibs_uf, 2),
        ibs_mun_valor_total: to_fixed(ibs_mun, 2),
        ibs_valor_total: to_fixed(round2(ibs_uf + ibs_mun), 2),
        cbs_valor_total: to_fixed(soma(|v| v.cbs), 2),
        ibs_cbs_is_valor_total: to_fixed(soma(|v| v.total_item), 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dia(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    fn item(classificacao: &'static str, liquido: f64, icms: f64) -> EntradaItem<'static> {
        EntradaItem { nome: "Prato", classificacao, valor_liquido: liquido, icms }
    }

    const A2026: Aliquotas = Aliquotas { cbs: 0.9, ibs_uf: 0.1, ibs_mun: 0.0 };
    const A2027: Aliquotas = Aliquotas { cbs: 11.2, ibs_uf: 0.05, ibs_mun: 0.05 };

    #[test]
    fn obrigatoriedade_por_regime_e_data() {
        let auto = ConfigReforma::default();
        let regular = ConfigReforma { envio: EnvioReforma::Regular, ..Default::default() };
        // Até 31/12/2026 nenhuma nota leva o grupo, em nenhum modo ou regime
        for crt in ["1", "2", "3", "4", ""] {
            assert!(!deve_enviar(&auto, crt, dia(2026, 12, 31)), "crt {crt:?}");
            assert!(!deve_enviar(&regular, crt, dia(2026, 12, 31)), "crt {crt:?}");
        }
        assert!(deve_enviar(&auto, "3", dia(2027, 1, 1)));
        // Simples espera o leiaute próprio; MEI não informa o grupo
        for crt in ["1", "2", "", "4"] {
            assert!(!deve_enviar(&auto, crt, dia(2027, 6, 1)), "crt {crt:?}");
        }
        assert!(deve_enviar(&regular, "1", dia(2027, 1, 1)));
        assert!(!deve_enviar(&regular, "4", dia(2027, 6, 1)));
        let nunca = ConfigReforma { envio: EnvioReforma::Nunca, ..Default::default() };
        assert!(!deve_enviar(&nunca, "3", dia(2027, 6, 1)));
    }

    #[test]
    fn modo_de_envio_da_configuracao() {
        assert_eq!(EnvioReforma::da_config(" Regular "), EnvioReforma::Regular);
        assert_eq!(EnvioReforma::da_config("nunca"), EnvioReforma::Nunca);
        assert_eq!(EnvioReforma::da_config(""), EnvioReforma::Automatico);
        assert_eq!(EnvioReforma::da_config("qualquer"), EnvioReforma::Automatico);
        for e in [EnvioReforma::Automatico, EnvioReforma::Regular, EnvioReforma::Nunca] {
            assert_eq!(EnvioReforma::da_config(e.codigo()), e);
        }
    }

    #[test]
    fn data_da_nota_e_a_de_brasilia() {
        use chrono::TimeZone;
        // 01:00 UTC de 1º de janeiro ainda é 31 de dezembro em Brasília
        assert_eq!(data_local(Utc.with_ymd_and_hms(2027, 1, 1, 1, 0, 0).unwrap()), dia(2026, 12, 31));
        assert_eq!(data_local(Utc.with_ymd_and_hms(2027, 1, 1, 3, 0, 0).unwrap()), dia(2027, 1, 1));
    }

    #[test]
    fn aliquotas_por_ano() {
        assert_eq!(aliquotas_do_ano(2026, None).unwrap(), A2026);
        assert_eq!(aliquotas_do_ano(2026, Some(11.2)).unwrap(), A2026); // em 2026 a configurada não vale
        assert_eq!(aliquotas_do_ano(2027, Some(11.2)).unwrap(), A2027);
        assert_eq!(aliquotas_do_ano(2028, Some(11.2)).unwrap(), A2027);
        for invalida in [None, Some(0.0), Some(-1.0), Some(100.0), Some(f64::NAN)] {
            let erro = aliquotas_do_ano(2027, invalida).unwrap_err().to_string();
            assert!(erro.contains("alíquota da CBS"), "{erro}");
        }
        assert!(aliquotas_do_ano(2029, Some(11.2)).unwrap_err().to_string().contains("2029"));
    }

    #[test]
    fn tributacao_integral_no_ano_de_teste() {
        let cfg = ConfigReforma::default();
        // Exemplo do guia da Focus: base 500 → CBS 4,50 e IBS 0,50
        let (c, v) = calcular_item(&cfg, A2026, 2026, Modelo::Nfe, &item("", 500.0, 0.0)).unwrap();
        assert_eq!((c.ibs_cbs_situacao_tributaria.as_str(), c.ibs_cbs_classificacao_tributaria.as_str()), ("000", "000001"));
        assert_eq!(c.ibs_cbs_base_calculo.as_deref(), Some("500.00"));
        assert_eq!((c.cbs_aliquota.as_deref(), c.cbs_valor.as_deref()), (Some("0.9000"), Some("4.50")));
        assert_eq!((c.ibs_uf_aliquota.as_deref(), c.ibs_uf_valor.as_deref()), (Some("0.1000"), Some("0.50")));
        assert_eq!((c.ibs_mun_aliquota.as_deref(), c.ibs_mun_valor.as_deref()), (Some("0.0000"), Some("0.00")));
        assert_eq!(c.ibs_valor_total.as_deref(), Some("0.50"));
        // Sem redução não vai grupo de redução (UB64-10)
        assert_eq!(c.cbs_percentual_reducao_aliquota, None);
        assert_eq!(c.cbs_aliquota_efetiva, None);
        // Em 2026 o total do item não soma os tributos
        assert_eq!(c.valor_total_item, "500.00");
        assert_eq!(v, ValoresItem { base: 500.0, ibs_uf: 0.5, ibs_mun: 0.0, cbs: 4.5, total_item: 500.0 });
    }

    #[test]
    fn icms_destacado_sai_da_base() {
        let (c, v) = calcular_item(&ConfigReforma::default(), A2026, 2026, Modelo::Nfce, &item("", 40.0, 7.6)).unwrap();
        assert_eq!(c.ibs_cbs_base_calculo.as_deref(), Some("32.40"));
        assert_eq!(c.cbs_valor.as_deref(), Some("0.29")); // 32,40 × 0,9%
        assert_eq!(v.total_item, 40.0);
    }

    #[test]
    fn bares_e_restaurantes_com_reducao_em_2027() {
        let cfg = ConfigReforma { classificacao_padrao: "200047".into(), ..Default::default() };
        let (c, v) = calcular_item(&cfg, A2027, 2027, Modelo::Nfce, &item("", 100.0, 0.0)).unwrap();
        assert_eq!((c.ibs_cbs_situacao_tributaria.as_str(), c.ibs_cbs_classificacao_tributaria.as_str()), ("200", "200047"));
        // 40% de redução: 11,2% → 6,72%; 0,05% → 0,03%
        assert_eq!(c.cbs_percentual_reducao_aliquota.as_deref(), Some("40.0000"));
        assert_eq!(c.cbs_aliquota_efetiva.as_deref(), Some("6.7200"));
        assert_eq!(c.cbs_valor.as_deref(), Some("6.72"));
        assert_eq!(c.ibs_uf_aliquota_efetiva.as_deref(), Some("0.0300"));
        assert_eq!(c.ibs_mun_aliquota_efetiva.as_deref(), Some("0.0300"));
        assert_eq!((c.ibs_uf_valor.as_deref(), c.ibs_mun_valor.as_deref()), (Some("0.03"), Some("0.03")));
        assert_eq!(c.ibs_valor_total.as_deref(), Some("0.06"));
        // A partir de 2027 o total do item soma IBS e CBS
        assert_eq!(c.valor_total_item, "106.78");
        assert_eq!(v.total_item, 106.78);
    }

    #[test]
    fn classificacao_do_item_vence_a_padrao() {
        let cfg = ConfigReforma { classificacao_padrao: "200047".into(), ..Default::default() };
        let (c, _) = calcular_item(&cfg, A2026, 2026, Modelo::Nfce, &item("000001", 10.0, 0.0)).unwrap();
        assert_eq!(c.ibs_cbs_classificacao_tributaria, "000001");
    }

    #[test]
    fn reducao_total_zera_o_tributo() {
        // Cesta básica: redução de 100%
        let (c, v) = calcular_item(&ConfigReforma::default(), A2027, 2027, Modelo::Nfce, &item("200003", 50.0, 0.0)).unwrap();
        assert_eq!(c.cbs_aliquota_efetiva.as_deref(), Some("0.0000"));
        assert_eq!((v.cbs, v.ibs_uf, v.ibs_mun, v.total_item), (0.0, 0.0, 0.0, 50.0));
    }

    #[test]
    fn cst_sem_tributacao_leva_so_os_codigos() {
        // Gorjeta fora da base (CST 410)
        let (c, v) = calcular_item(&ConfigReforma::default(), A2027, 2027, Modelo::Nfce, &item("410019", 15.0, 0.0)).unwrap();
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "ibs_cbs_situacao_tributaria": "410",
                "ibs_cbs_classificacao_tributaria": "410019",
                "valor_total_item": "15.00"
            })
        );
        assert_eq!(v, ValoresItem { total_item: 15.0, ..Default::default() });
    }

    #[test]
    fn doacao_leva_o_indicador() {
        let cfg = ConfigReforma::default();
        let (c, _) = calcular_item(&cfg, A2027, 2027, Modelo::Nfce, &item("410003", 10.0, 0.0)).unwrap();
        assert_eq!(c.ibs_cbs_indicacao_doacao.as_deref(), Some("1"));
        let (c, _) = calcular_item(&cfg, A2027, 2027, Modelo::Nfce, &item("000001", 10.0, 0.0)).unwrap();
        assert_eq!(c.ibs_cbs_indicacao_doacao, None);
    }

    #[test]
    fn classificacao_invalida_barra_a_emissao() {
        let cfg = ConfigReforma::default();
        let erro = |cod: &'static str, modelo| calcular_item(&cfg, A2026, 2026, modelo, &item(cod, 10.0, 0.0)).unwrap_err().to_string();
        assert!(erro("123456", Modelo::Nfce).contains("não existe na tabela oficial"));
        // 200005 (dispositivos médicos para a administração pública) vale em NF-e e não em NFC-e
        assert!(erro("200005", Modelo::Nfce).contains("não pode ser usado em NFC-e"));
        assert!(calcular_item(&cfg, A2026, 2026, Modelo::Nfe, &item("200005", 10.0, 0.0)).is_ok());
        // Hotelaria (200048) é de NFS-e: não vale em nenhum dos dois
        assert!(erro("200048", Modelo::Nfe).contains("não pode ser usado em NF-e"));
        // Monofasia de combustíveis: grupo que o emissor não monta
        assert!(erro("620001", Modelo::Nfe).contains("ainda não monta"));
        assert!(erro("123456", Modelo::Nfce).contains("\"Prato\""));
    }

    #[test]
    fn totais_sao_a_soma_dos_itens() {
        let cfg = ConfigReforma::default();
        let valores: Vec<ValoresItem> = [500.0, 200.0]
            .iter()
            .map(|&v| calcular_item(&cfg, A2026, 2026, Modelo::Nfe, &item("", v, 0.0)).unwrap().1)
            .collect();
        // Mesmos números do exemplo de NF-e da Focus (700,00): CBS 6,30 e IBS 0,70
        assert_eq!(
            totalizar(&valores),
            TotaisReforma {
                ibs_cbs_base_calculo: "700.00".into(),
                ibs_uf_valor_total: "0.70".into(),
                ibs_mun_valor_total: "0.00".into(),
                ibs_valor_total: "0.70".into(),
                cbs_valor_total: "6.30".into(),
                ibs_cbs_is_valor_total: "700.00".into(),
            }
        );
        assert_eq!(totalizar(&[]).ibs_cbs_is_valor_total, "0.00");
    }

    #[test]
    fn toda_classificacao_da_tabela_e_calculada_ou_recusada_com_motivo() {
        // Tudo o que vale em NFC-e sai, menos os que pedem grupo próprio: monofásico de combustível (620006)
        // e os dois com estorno de crédito (cooperativa 200054 e doação 410026)
        for c in Base::embutida().classificacoes_nfce("2027-01-04") {
            let r = calcular_item(&ConfigReforma::default(), A2027, 2027, Modelo::Nfce, &item("", 100.0, 0.0).with(&c.codigo));
            let recusado = ["620006", "200054", "410026"].contains(&c.codigo.as_str());
            assert_eq!(r.is_ok(), !recusado, "{}: {:?}", c.codigo, r.err().map(|e| e.to_string()));
        }
        for c in Base::embutida().classificacoes() {
            for modelo in [Modelo::Nfce, Modelo::Nfe] {
                let r = calcular_item(&ConfigReforma::default(), A2027, 2027, modelo, &item("", 100.0, 0.0).with(&c.codigo));
                if let Ok((campos, v)) = r {
                    assert_eq!(campos.ibs_cbs_base_calculo.is_some(), c.exige_tributacao, "{}", c.codigo);
                    assert!(v.cbs >= 0.0 && v.cbs <= 11.2 && v.total_item >= 100.0, "{}", c.codigo);
                }
            }
        }
    }

    impl EntradaItem<'static> {
        fn with(mut self, codigo: &str) -> Self {
            // Vaza a string só no teste, para caber no tempo de vida 'static do auxiliar
            self.classificacao = Box::leak(codigo.to_string().into_boxed_str());
            self
        }
    }
}
