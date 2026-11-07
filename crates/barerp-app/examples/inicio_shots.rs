//! Prints da tela Início sem abrir janela, em tema escuro e claro, com números inventados (não usa banco):
//! `cargo run -p barerp-app --example inicio_shots -- <pasta>` (`BARERP_SHOT_SIZE=1366x768` para notebook).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel};

use barerp_app::{AppWindow, CaixaStore, InicioStore, Page, Theme};

static SIZE: std::sync::LazyLock<(u32, u32)> = std::sync::LazyLock::new(|| {
    std::env::var("BARERP_SHOT_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
        .unwrap_or((1440, 900))
});

struct OffscreenPlatform {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for OffscreenPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

fn save(window: &MinimalSoftwareWindow, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut buffer = vec![Rgb8Pixel::default(); (SIZE.0 * SIZE.1) as usize];
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        renderer.render(&mut buffer, SIZE.0 as usize);
    });
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, SIZE.0, SIZE.1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = buffer.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    encoder.write_header()?.write_image_data(&bytes)?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("informe a pasta de saída")?);
    std::fs::create_dir_all(&out)?;

    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(PhysicalSize::new(SIZE.0, SIZE.1));
    slint::platform::set_platform(Box::new(OffscreenPlatform { window: window.clone() }))?;

    let ui = AppWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_user_name("Pablo".into());
    ui.set_user_role("ADMIN".into());
    ui.set_compact(SIZE.0 < 1500);
    ui.set_tiny(SIZE.0 < 1180);
    ui.set_kds_total(6);
    ui.global::<CaixaStore>().set_is_open(true);
    ui.set_page(Page::Home);

    let s = ui.global::<InicioStore>();
    s.set_greeting("Boa noite".into());
    s.set_date_text("sábado, 7 de novembro".into());
    s.set_clock("21:42".into());
    s.set_sales_value("R$ 4.873,50".into());
    s.set_sales_sub("128 vendas".into());
    s.set_tables_value("9 de 24".into());
    s.set_tables_sub("R$ 1.236,00 em aberto".into());
    s.set_kds_value("6 itens".into());
    s.set_kds_sub("mais antigo há 4 min".into());
    s.set_notes_value("3 NF-e".into());
    s.set_notes_sub("de fornecedores".into());
    s.set_devices(3);
    s.set_terminal("CAIXA-01".into());
    s.set_backup_text("hoje, 18:00".into());
    ui.show()?;

    for (dark, suffix) in [(true, "escuro"), (false, "claro")] {
        ui.global::<Theme>().set_dark(dark);
        for (tab, name) in [(0, "principal"), (4, "fiscal")] {
            ui.global::<InicioStore>().set_tab(tab);
            save(&window, &out.join(format!("i{}-inicio-{name}-{suffix}.png", tab + 1)))?;
        }
        ui.global::<InicioStore>().set_tab(0);
    }
    Ok(())
}
