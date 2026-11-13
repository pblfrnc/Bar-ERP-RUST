//! Consulta a base pela linha de comando:
//! `cargo run -p barerp-conhecimento --example perguntar -- "a gorjeta entra na base do IBS?"`

use barerp_conhecimento::Base;

fn main() {
    let pergunta = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if pergunta.trim().is_empty() {
        eprintln!("uso: perguntar <pergunta>");
        std::process::exit(2);
    }
    match Base::embutida().contexto(&pergunta, 4) {
        Some(contexto) => println!("{contexto}"),
        None => println!("A base não tem nada sobre isso."),
    }
}
