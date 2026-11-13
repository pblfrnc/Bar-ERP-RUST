//! Motor fiscal no Módulo Fiscal: Saneamento fiscal do estoque e Grupos tributários
//! (`ui/pages/fiscal_tributacao.slint`). As regras ficam em `barerp_core::tributacao`; o banco em
//! `barerp_db::tributacao`. Aqui: ler as notas de compra, achar o item de cada produto no XML do fornecedor,
//! classificar, diagnosticar e gravar o que o operador confirmou.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use barerp_core::fiscal_doc::sanitize_cest;
use barerp_core::tributacao::{self as trib, Classificacao, Confianca, GrupoFiscal, Gravidade, Pendencia, Regime, TipoItem, ORIGENS};
use barerp_db::tributacao::{self as dbt, AlteracaoFiscal, ProdutoSaneamento};
use barerp_fiscal::{ler_nfe_xml, ItemXml};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::ctx::AppCtx;
use crate::{AppWindow, TrGrupo, TrProduto, TributacaoStore};

/// Quantos produtos a lista mostra de uma vez (o resto aparece pela busca ou pelos filtros).
const LIMITE_LISTA: usize = 200;

struct Linha {
    p: ProdutoSaneamento,
    sugestao: Classificacao,
    pendencias: Vec<Pendencia>,
    /// O que aceitar a sugestão mudaria (`None` = a sugestão já é o cadastro atual).
    mudanca: Option<AlteracaoFiscal>,
}

#[derive(Default)]
struct Estado {
    normal: bool,
    grupos: Vec<GrupoFiscal>,
    contagem: HashMap<String, i64>,
    linhas: Vec<Linha>,
    /// Produto aberto na edição.
    editando: Option<String>,
}

impl Estado {
    fn regime(&self) -> Regime {
        if self.normal {
            Regime::Normal
        } else {
            Regime::Simples
        }
    }
    fn grupo(&self, id: Option<&str>) -> Option<&GrupoFiscal> {
        id.and_then(|id| self.grupos.iter().find(|g| g.id == id))
    }
}

thread_local! {
    static ESTADO: RefCell<Estado> = RefCell::new(Estado::default());
}

fn store(ui: &AppWindow) -> TributacaoStore<'_> {
    ui.global::<TributacaoStore>()
}

fn modelo<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}

fn so_digitos(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// "22030000" → "2203.00.00"
fn ncm_fmt(ncm: &str) -> String {
    let d = so_digitos(ncm);
    if d.len() == 8 {
        format!("{}.{}.{}", &d[..4], &d[4..6], &d[6..])
    } else {
        d
    }
}

/// "0302100" → "03.021.00"
fn cest_fmt(cest: &str) -> String {
    match sanitize_cest(cest) {
        Some(c) => format!("{}.{}.{}", &c[..2], &c[2..5], &c[5..]),
        None => so_digitos(cest),
    }
}

fn origem_nome(codigo: &str) -> String {
    ORIGENS.iter().find(|(c, _)| *c == codigo.trim()).map(|(c, n)| format!("{c} — {n}")).unwrap_or_default()
}

fn nome_regime(crt: &str) -> &'static str {
    match crt.trim() {
        "3" => "Regime normal (Lucro Presumido/Real)",
        "4" => "MEI",
        "2" => "Simples Nacional (excesso de sublimite)",
        _ => "Simples Nacional",
    }
}

// ============================================================
// Ligação dos callbacks
// ============================================================

pub(super) fn bind(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    s.set_ed_origens(modelo(ORIGENS.iter().map(|(c, n)| SharedString::from(format!("{c} — {n}"))).collect()));

    let c = ctx.clone();
    s.on_gr_novo(move || grupo_novo(&c));
    let c = ctx.clone();
    s.on_gr_editar(move |id| grupo_editar(&c, &id));
    let c = ctx.clone();
    s.on_gr_salvar(move || grupo_salvar(&c));
    let c = ctx.clone();
    s.on_gr_excluir(move || grupo_excluir(&c));

    let c = ctx.clone();
    s.on_sn_recarregar(move || abrir_saneamento(&c));
    let c = ctx.clone();
    s.on_sn_filtrar(move || {
        if let Some(ui) = c.ui() {
            mostrar_lista(&ui);
        }
    });
    let c = ctx.clone();
    s.on_sn_aceitar(move |id| aceitar(&c, vec![id.to_string()]));
    let c = ctx.clone();
    s.on_sn_aceitar_altas(move || {
        let ids = ESTADO.with(|e| {
            e.borrow()
                .linhas
                .iter()
                .filter(|l| l.mudanca.is_some() && l.sugestao.confianca == Confianca::Alta)
                .map(|l| l.p.id.clone())
                .collect::<Vec<_>>()
        });
        aceitar(&c, ids);
    });
    let c = ctx.clone();
    s.on_sn_revisado(move |id| {
        let a = AlteracaoFiscal { product_id: id.to_string(), revisado: true, ..Default::default() };
        gravar(&c, vec![a], "Produto marcado como revisado.".into());
    });
    let c = ctx.clone();
    s.on_sn_editar(move |id| editar(&c, &id));
    let c = ctx.clone();
    s.on_sn_exportar(move || exportar(&c));

    let c = ctx.clone();
    s.on_ed_mudou(move || {
        if let Some(ui) = c.ui() {
            previa_edicao(&ui);
        }
    });
    let c = ctx.clone();
    s.on_ed_usar_sugestao(move || usar_sugestao(&c));
    let c = ctx.clone();
    s.on_ed_salvar(move || salvar_edicao(&c));
}

// ============================================================
// Grupos tributários
// ============================================================

pub(super) fn abrir_grupos(ctx: &AppCtx) {
    let db = ctx.db.clone();
    ctx.spawn(
        async move {
            let crt = barerp_db::notas::ler_config_fiscal(&db).await?.and_then(|c| c.crt).unwrap_or_default();
            let grupos = dbt::listar_grupos(&db).await?;
            let contagem = dbt::produtos_por_grupo(&db).await?;
            Ok::<_, barerp_db::DbError>((crt, grupos, contagem))
        },
        |ui, r| match r {
            Ok((crt, grupos, contagem)) => {
                ESTADO.with(|e| {
                    let mut e = e.borrow_mut();
                    e.normal = Regime::do_crt(&crt) == Regime::Normal;
                    e.grupos = grupos;
                    e.contagem = contagem;
                });
                store(ui).set_regime(nome_regime(&crt).into());
                mostrar_grupos(ui);
            }
            Err(e) => store(ui).set_gr_erro(format!("Não foi possível carregar os grupos: {e}").into()),
        },
    );
}

fn mostrar_grupos(ui: &AppWindow) {
    let s = store(ui);
    let (lista, nao_validados) = ESTADO.with(|e| {
        let e = e.borrow();
        let lista: Vec<TrGrupo> = e
            .grupos
            .iter()
            .map(|g| {
                let codigos = if g.tipo_item.vendavel() {
                    let mut c = format!(
                        "CFOP {} · CSOSN {} · CST ICMS {} · PIS {} · COFINS {}",
                        vazio(&g.cfop),
                        vazio(&g.csosn),
                        vazio(&g.cst_icms),
                        vazio(&g.pis_cst),
                        vazio(&g.cofins_cst)
                    );
                    if let Some(a) = g.aliquota_icms {
                        c.push_str(&format!(" · ICMS {}%", a.to_string().replace('.', ",")));
                    }
                    c
                } else {
                    "Não sai em nota de venda".into()
                };
                let marcas: Vec<&str> = [
                    (g.substituicao, "Substituição tributária"),
                    (g.monofasico, "PIS/COFINS monofásico"),
                    (g.exige_cest, "CEST obrigatório"),
                ]
                .into_iter()
                .filter_map(|(on, t)| on.then_some(t))
                .collect();
                TrGrupo {
                    id: g.id.clone().into(),
                    nome: g.nome.clone().into(),
                    descricao: g.descricao.clone().into(),
                    tipo: g.tipo_item.nome().into(),
                    codigos: codigos.into(),
                    marcas: marcas.join(" · ").into(),
                    validado: g.validado,
                    vendavel: g.tipo_item.vendavel(),
                    produtos: *e.contagem.get(&g.id).unwrap_or(&0) as i32,
                }
            })
            .collect();
        let nao = e.grupos.iter().filter(|g| !g.validado).count();
        (lista, nao)
    });
    s.set_grupos(modelo(lista));
    s.set_nao_validados(nao_validados as i32);
}

fn vazio(s: &str) -> &str {
    if s.trim().is_empty() {
        "—"
    } else {
        s.trim()
    }
}

fn tipo_indice(t: TipoItem) -> i32 {
    TipoItem::TODOS.iter().position(|x| *x == t).unwrap_or(0) as i32
}

fn tipo_do_indice(i: i32) -> TipoItem {
    TipoItem::TODOS.get(i.max(0) as usize).copied().unwrap_or_default()
}

fn grupo_novo(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    s.set_gr_id(SharedString::new());
    s.set_gr_nome(SharedString::new());
    s.set_gr_descricao(SharedString::new());
    s.set_gr_tipo(0);
    s.set_gr_cfop("5102".into());
    s.set_gr_csosn("102".into());
    s.set_gr_cst("00".into());
    s.set_gr_aliquota(SharedString::new());
    s.set_gr_pis("07".into());
    s.set_gr_cofins("07".into());
    s.set_gr_st(false);
    s.set_gr_mono(false);
    s.set_gr_cest(false);
    s.set_gr_validado(false);
    s.set_gr_produtos(0);
    s.set_gr_erro(SharedString::new());
    s.set_gr_aberto(true);
}

fn grupo_editar(ctx: &AppCtx, id: &str) {
    let Some(ui) = ctx.ui() else { return };
    let Some((g, n)) = ESTADO.with(|e| {
        let e = e.borrow();
        e.grupos.iter().find(|g| g.id == id).cloned().map(|g| {
            let n = *e.contagem.get(&g.id).unwrap_or(&0);
            (g, n)
        })
    }) else {
        return;
    };
    let s = store(&ui);
    s.set_gr_id(g.id.into());
    s.set_gr_nome(g.nome.into());
    s.set_gr_descricao(g.descricao.into());
    s.set_gr_tipo(tipo_indice(g.tipo_item));
    s.set_gr_cfop(g.cfop.into());
    s.set_gr_csosn(g.csosn.into());
    s.set_gr_cst(g.cst_icms.into());
    s.set_gr_aliquota(g.aliquota_icms.map(|a| a.to_string().replace('.', ",")).unwrap_or_default().into());
    s.set_gr_pis(g.pis_cst.into());
    s.set_gr_cofins(g.cofins_cst.into());
    s.set_gr_cclasstrib(g.cclasstrib.into());
    s.set_gr_st(g.substituicao);
    s.set_gr_mono(g.monofasico);
    s.set_gr_cest(g.exige_cest);
    s.set_gr_validado(g.validado);
    s.set_gr_produtos(n as i32);
    s.set_gr_erro(SharedString::new());
    s.set_gr_aberto(true);
}

fn grupo_salvar(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    let aliquota_txt = s.get_gr_aliquota().trim().replace(',', ".");
    let aliquota = if aliquota_txt.is_empty() {
        None
    } else {
        match aliquota_txt.parse::<f64>() {
            Ok(a) if (0.0..=100.0).contains(&a) => Some(a),
            _ => {
                s.set_gr_erro("Alíquota do ICMS inválida (use um número entre 0 e 100, ex.: 19 ou 20,5).".into());
                return;
            }
        }
    };
    let tipo = tipo_do_indice(s.get_gr_tipo());
    let vendavel = tipo.vendavel();
    let campo = |v: SharedString| if vendavel { v.trim().to_string() } else { String::new() };
    let g = GrupoFiscal {
        id: s.get_gr_id().to_string(),
        nome: s.get_gr_nome().trim().to_string(),
        descricao: s.get_gr_descricao().trim().to_string(),
        tipo_item: tipo,
        cfop: campo(s.get_gr_cfop()),
        csosn: campo(s.get_gr_csosn()),
        cst_icms: campo(s.get_gr_cst()),
        aliquota_icms: if vendavel { aliquota } else { None },
        pis_cst: campo(s.get_gr_pis()),
        cofins_cst: campo(s.get_gr_cofins()),
        substituicao: vendavel && s.get_gr_st(),
        monofasico: vendavel && s.get_gr_mono(),
        exige_cest: vendavel && s.get_gr_cest(),
        validado: s.get_gr_validado(),
        cclasstrib: campo(s.get_gr_cclasstrib()),
    };
    s.set_gr_salvando(true);
    s.set_gr_erro(SharedString::new());
    let db = ctx.db.clone();
    let c = ctx.clone();
    ctx.spawn(async move { dbt::salvar_grupo(&db, &g).await }, move |ui, r| {
        let s = store(ui);
        s.set_gr_salvando(false);
        match r {
            Ok(_) => {
                s.set_gr_aberto(false);
                abrir_grupos(&c);
            }
            Err(e) => s.set_gr_erro(e.to_string().into()),
        }
    });
}

fn grupo_excluir(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let id = store(&ui).get_gr_id().to_string();
    if id.is_empty() {
        return;
    }
    let db = ctx.db.clone();
    let c = ctx.clone();
    ctx.spawn(async move { dbt::excluir_grupo(&db, &id).await }, move |ui, r| match r {
        Ok(()) => {
            store(ui).set_gr_aberto(false);
            abrir_grupos(&c);
        }
        Err(e) => store(ui).set_gr_erro(e.to_string().into()),
    });
}

// ============================================================
// Saneamento fiscal
// ============================================================

/// EAN só com os dígitos significativos (sem zeros à esquerda), para comparar GTIN-13 com GTIN-14.
fn ean_chave(ean: &str) -> String {
    so_digitos(ean).trim_start_matches('0').to_string()
}

fn palavras(nome: &str) -> HashSet<String> {
    nome.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| p.chars().count() >= 3)
        .map(str::to_string)
        .collect()
}

/// O item da nota de compra que corresponde ao produto: pelo EAN (unidade ou caixa), pelo nome parecido ou,
/// por último, pelo NCM quando só um item da nota tem o NCM do produto.
fn item_do_produto<'a>(itens: &'a [ItemXml], p: &ProdutoSaneamento) -> Option<&'a ItemXml> {
    let eans: Vec<String> = [&p.ean, &p.box_ean].iter().map(|e| ean_chave(e)).filter(|e| e.len() >= 7).collect();
    if let Some(i) = itens.iter().find(|i| i.ean.as_deref().map(ean_chave).is_some_and(|e| eans.contains(&e))) {
        return Some(i);
    }
    let alvo = palavras(&p.cadastro.nome);
    if !alvo.is_empty() {
        let melhor = itens
            .iter()
            .map(|i| {
                let w = palavras(&i.nome);
                let comuns = alvo.intersection(&w).count() as f64;
                let total = alvo.union(&w).count().max(1) as f64;
                (comuns / total, i)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((nota, i)) = melhor {
            if nota >= 0.4 {
                return Some(i);
            }
        }
    }
    if itens.len() == 1 {
        return itens.first();
    }
    let ncm = so_digitos(&p.cadastro.ncm);
    let mesmos: Vec<&ItemXml> = itens.iter().filter(|i| i.ncm.as_deref().map(so_digitos).as_deref() == Some(ncm.as_str())).collect();
    (ncm.len() == 8 && mesmos.len() == 1).then(|| mesmos[0])
}

/// O que aceitar a sugestão muda no cadastro. NCM só entra se o atual for inválido.
fn mudanca(p: &ProdutoSaneamento, s: &Classificacao, grupos: &[GrupoFiscal]) -> Option<AlteracaoFiscal> {
    let cad = &p.cadastro;
    let mut a = AlteracaoFiscal { product_id: p.id.clone(), ..Default::default() };
    let mut muda = false;
    if grupos.iter().any(|g| g.id == s.grupo_id) && cad.grupo_id.as_deref() != Some(s.grupo_id) {
        a.grupo_id = Some(s.grupo_id.to_string());
        muda = true;
    }
    if cad.tipo_item != Some(s.tipo_item) {
        a.tipo_item = Some(s.tipo_item);
        muda = true;
    }
    if let Some(o) = s.origem.as_ref().filter(|o| **o != cad.origem.trim()) {
        a.origem = Some(o.clone());
        muda = true;
    }
    if let Some(c) = s.cest.as_ref().filter(|c| sanitize_cest(&cad.cest).as_ref() != Some(*c)) {
        a.cest = Some(c.clone());
        muda = true;
    }
    if let Some(n) = s.ncm.as_ref().filter(|_| !trib::ncm_valido(&cad.ncm)) {
        a.ncm = Some(n.clone());
        muda = true;
    }
    if !muda {
        return None;
    }
    a.fonte = match p.fatos.compra.as_ref() {
        Some(c) => format!("Saneamento ({})", c.descricao_nota),
        None => "Saneamento (sugestão)".into(),
    };
    a.revisado = true;
    Some(a)
}

pub(super) fn abrir_saneamento(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    s.set_sn_carregando(true);
    let db = ctx.db.clone();
    ctx.spawn(
        async move {
            let crt = barerp_db::notas::ler_config_fiscal(&db).await?.and_then(|c| c.crt).unwrap_or_default();
            let grupos = dbt::listar_grupos(&db).await?;
            let contagem = dbt::produtos_por_grupo(&db).await?;
            let mut produtos = dbt::produtos_para_saneamento(&db).await?;
            let chaves: Vec<String> = produtos.iter().filter_map(|p| p.chave_compra.clone()).collect();
            // Cada XML é lido uma vez, mesmo com vários produtos da mesma nota
            let notas: HashMap<String, (String, Vec<ItemXml>)> = dbt::notas_de_compra(&db, &chaves)
                .await?
                .into_iter()
                .filter_map(|n| ler_nfe_xml(&n.xml).ok().map(|x| (n.chave, (n.descricao, x.itens))))
                .collect();
            for p in &mut produtos {
                let Some((descricao, itens)) = p.chave_compra.as_ref().and_then(|c| notas.get(c)) else { continue };
                if let Some(item) = item_do_produto(itens, p) {
                    p.fatos.compra = Some(item.compra(descricao));
                }
            }
            Ok::<_, barerp_db::DbError>((crt, grupos, contagem, produtos))
        },
        |ui, r| {
            let s = store(ui);
            s.set_sn_carregando(false);
            match r {
                Ok((crt, grupos, contagem, produtos)) => {
                    let regime = Regime::do_crt(&crt);
                    let linhas: Vec<Linha> = produtos
                        .into_iter()
                        .map(|p| {
                            let grupo = p.cadastro.grupo_id.as_deref().and_then(|id| grupos.iter().find(|g| g.id == id));
                            let pendencias = trib::diagnosticar(regime, &p.cadastro, grupo);
                            let sugestao = trib::classificar(&p.fatos);
                            let mudanca = mudanca(&p, &sugestao, &grupos);
                            Linha { p, sugestao, pendencias, mudanca }
                        })
                        .collect();
                    ESTADO.with(|e| {
                        let mut e = e.borrow_mut();
                        e.normal = regime == Regime::Normal;
                        e.grupos = grupos;
                        e.contagem = contagem;
                        e.linhas = linhas;
                    });
                    s.set_regime(nome_regime(&crt).into());
                    mostrar_grupos(ui);
                    mostrar_lista(ui);
                }
                Err(e) => {
                    s.set_sn_aviso_erro(true);
                    s.set_sn_aviso(format!("Não foi possível ler os produtos: {e}").into());
                }
            }
        },
    );
}

fn bloqueia(l: &Linha) -> bool {
    l.pendencias.iter().any(|p| p.gravidade == Gravidade::Bloqueia)
}

fn tem_grupo(e: &Estado, l: &Linha) -> bool {
    e.grupo(l.p.cadastro.grupo_id.as_deref()).is_some()
}

fn passa_filtro(e: &Estado, l: &Linha, filtro: i32) -> bool {
    match filtro {
        1 => bloqueia(l),
        2 => !tem_grupo(e, l),
        3 => tem_grupo(e, l) && !l.p.revisado,
        4 => tem_grupo(e, l) && l.p.revisado && !bloqueia(l),
        _ => true,
    }
}

fn texto_sugestao(e: &Estado, l: &Linha) -> String {
    let s = &l.sugestao;
    let mut partes = vec![e.grupo(Some(s.grupo_id)).map(|g| g.nome.clone()).unwrap_or_else(|| s.tipo_item.nome().to_string())];
    partes.push(s.tipo_item.nome().to_string());
    if let Some(m) = &l.mudanca {
        if let Some(o) = &m.origem {
            partes.push(format!("origem {o}"));
        }
        if let Some(c) = &m.cest {
            partes.push(format!("CEST {}", cest_fmt(c)));
        }
        if let Some(n) = &m.ncm {
            partes.push(format!("NCM {}", ncm_fmt(n)));
        }
    }
    partes.dedup();
    partes.join(" · ")
}

fn linha_tela(e: &Estado, l: &Linha) -> TrProduto {
    let cad = &l.p.cadastro;
    let grupo = e.grupo(cad.grupo_id.as_deref());
    let tipo = cad.tipo_item.or(grupo.map(|g| g.tipo_item));
    let mut detalhe = Vec::new();
    if !l.p.codigo.is_empty() {
        detalhe.push(format!("Cód. {}", l.p.codigo));
    }
    if !l.p.categoria.is_empty() {
        detalhe.push(l.p.categoria.clone());
    }
    detalhe.push(barerp_core::money::brl(l.p.preco));
    detalhe.push(format!("estoque {}", l.p.estoque.round() as i64));
    let ncm = if cad.ncm.trim().is_empty() { "sem NCM".to_string() } else { format!("NCM {}", ncm_fmt(&cad.ncm)) };
    let cest = if cad.cest.trim().is_empty() { "sem CEST".to_string() } else { format!("CEST {}", cest_fmt(&cad.cest)) };
    let origem = if cad.origem.trim().is_empty() { "origem 0 (padrão)".to_string() } else { format!("origem {}", cad.origem.trim()) };
    let nota = match grupo {
        Some(g) if !g.tipo_item.vendavel() => "Não sai em nota de venda".to_string(),
        _ => {
            let t = trib::tributacao(e.regime(), cad, grupo);
            let icms = if e.regime() == Regime::Simples { "CSOSN" } else { "CST" };
            format!("Na nota: CFOP {} · {icms} {} · PIS/COFINS {}/{}", t.cfop, t.icms, t.pis_cst, t.cofins_cst)
        }
    };
    // O aviso de grupo não conferido aparece uma vez no topo, não em cada produto
    let visiveis: Vec<&Pendencia> = l.pendencias.iter().filter(|p| p.codigo != "validacao").collect();
    let gravidade = if visiveis.iter().any(|p| p.gravidade == Gravidade::Bloqueia) {
        2
    } else if visiveis.is_empty() {
        0
    } else {
        1
    };
    let confianca = match l.sugestao.confianca {
        Confianca::Alta => 2,
        Confianca::Media => 1,
        Confianca::Baixa => 0,
    };
    TrProduto {
        id: l.p.id.clone().into(),
        nome: cad.nome.clone().into(),
        detalhe: detalhe.join(" · ").into(),
        tipo: tipo.map(TipoItem::nome).unwrap_or("Tipo não definido").into(),
        grupo: match (grupo, cad.grupo_id.is_some()) {
            (Some(g), _) => g.nome.clone(),
            (None, true) => "Grupo excluído".into(),
            (None, false) => "Sem grupo".into(),
        }
        .into(),
        tem_grupo: grupo.is_some(),
        fiscal: format!("{ncm} · {cest} · {origem}").into(),
        nota: nota.into(),
        pendencias: modelo(visiveis.iter().map(|p| SharedString::from(p.mensagem.as_str())).collect()),
        gravidade,
        revisado: l.p.revisado,
        fonte: l.p.fonte.clone().into(),
        sugestao: l.mudanca.is_some(),
        sug_texto: texto_sugestao(e, l).into(),
        sug_motivos: l.sugestao.motivos.join(" ").into(),
        sug_confianca: confianca,
    }
}

fn mostrar_lista(ui: &AppWindow) {
    let s = store(ui);
    let busca = s.get_sn_busca().trim().to_lowercase();
    let filtro = s.get_sn_filtro();
    ESTADO.with(|e| {
        let e = e.borrow();
        let conta = |f: i32| e.linhas.iter().filter(|l| passa_filtro(&e, l, f)).count() as i32;
        s.set_sn_total(e.linhas.len() as i32);
        s.set_sn_bloqueiam(conta(1));
        s.set_sn_sem_grupo(conta(2));
        s.set_sn_revisar(conta(3));
        s.set_sn_prontos(conta(4));
        s.set_sn_altas(e.linhas.iter().filter(|l| l.mudanca.is_some() && l.sugestao.confianca == Confianca::Alta).count() as i32);
        let filtradas: Vec<&Linha> = e
            .linhas
            .iter()
            .filter(|l| passa_filtro(&e, l, filtro))
            .filter(|l| {
                if busca.is_empty() {
                    return true;
                }
                let grupo = e.grupo(l.p.cadastro.grupo_id.as_deref()).map(|g| g.nome.to_lowercase()).unwrap_or_default();
                l.p.cadastro.nome.to_lowercase().contains(&busca)
                    || l.p.codigo.to_lowercase().contains(&busca)
                    || so_digitos(&l.p.cadastro.ncm).contains(&so_digitos(&busca)) && !so_digitos(&busca).is_empty()
                    || l.p.categoria.to_lowercase().contains(&busca)
                    || grupo.contains(&busca)
            })
            .collect();
        // Os que bloqueiam a nota primeiro, depois os sem grupo, depois o resto (ordem alfabética dentro)
        let mut ordenadas = filtradas;
        ordenadas.sort_by_key(|l| (!bloqueia(l), tem_grupo(&e, l), l.p.revisado));
        let total = ordenadas.len();
        s.set_sn_mostrando(if total > LIMITE_LISTA {
            format!("Mostrando {LIMITE_LISTA} de {total} produtos. Use a busca ou os quadros acima para achar os outros.").into()
        } else if total == 0 && !e.linhas.is_empty() {
            "Nenhum produto neste filtro.".into()
        } else {
            SharedString::new()
        });
        let linhas: Vec<TrProduto> = ordenadas.into_iter().take(LIMITE_LISTA).map(|l| linha_tela(&e, l)).collect();
        s.set_produtos(modelo(linhas));
    });
}

fn aceitar(ctx: &AppCtx, ids: Vec<String>) {
    let alteracoes: Vec<AlteracaoFiscal> = ESTADO.with(|e| {
        e.borrow().linhas.iter().filter(|l| ids.contains(&l.p.id)).filter_map(|l| l.mudanca.clone()).collect()
    });
    if alteracoes.is_empty() {
        return;
    }
    let n = alteracoes.len();
    let msg = if n == 1 { "Sugestão aplicada.".to_string() } else { format!("{n} sugestões aplicadas.") };
    gravar(ctx, alteracoes, msg);
}

fn gravar(ctx: &AppCtx, alteracoes: Vec<AlteracaoFiscal>, msg: String) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    s.set_sn_ocupado(true);
    s.set_sn_aviso(SharedString::new());
    let db = ctx.db.clone();
    let c = ctx.clone();
    ctx.spawn(async move { dbt::aplicar(&db, &alteracoes).await }, move |ui, r| {
        let s = store(ui);
        s.set_sn_ocupado(false);
        match r {
            Ok(_) => {
                s.set_sn_aviso_erro(false);
                s.set_sn_aviso(msg.into());
                abrir_saneamento(&c);
            }
            Err(e) => {
                s.set_sn_aviso_erro(true);
                s.set_sn_aviso(format!("Nada foi gravado: {e}").into());
            }
        }
    });
}

// ---------- Edição de um produto ----------

fn editar(ctx: &AppCtx, id: &str) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    let achou = ESTADO.with(|e| {
        let mut e = e.borrow_mut();
        let Some(l) = e.linhas.iter().find(|l| l.p.id == id) else { return false };
        let cad = l.p.cadastro.clone();
        let tipo = cad.tipo_item.or(e.grupo(cad.grupo_id.as_deref()).map(|g| g.tipo_item)).unwrap_or(l.sugestao.tipo_item);
        let grupo_idx = cad.grupo_id.as_deref().and_then(|g| e.grupos.iter().position(|x| x.id == g)).map_or(0, |i| i + 1);
        let sugestao = if l.mudanca.is_some() {
            format!("Sugestão ({}): {}. {}", l.sugestao.confianca.nome(), texto_sugestao(&e, l), l.sugestao.motivos.join(" "))
        } else {
            String::new()
        };
        let mut nomes = vec![SharedString::from("Sem grupo (regra antiga)")];
        nomes.extend(e.grupos.iter().map(|g| SharedString::from(format!("{} — {}", g.nome, g.tipo_item.nome()))));
        s.set_ed_nome(cad.nome.clone().into());
        s.set_ed_tipo(tipo_indice(tipo));
        s.set_ed_grupos(modelo(nomes));
        s.set_ed_grupo(grupo_idx as i32);
        s.set_ed_origem(ORIGENS.iter().position(|(c, _)| *c == cad.origem.trim()).unwrap_or(0) as i32);
        s.set_ed_ncm(so_digitos(&cad.ncm).into());
        s.set_ed_cest(so_digitos(&cad.cest).into());
        s.set_ed_sugestao(sugestao.into());
        s.set_ed_erro(SharedString::new());
        e.editando = Some(id.to_string());
        true
    });
    if achou {
        previa_edicao(&ui);
        s.set_ed_aberto(true);
    }
}

/// Cadastro e grupo como estão no formulário da edição.
fn cadastro_da_edicao(ui: &AppWindow, e: &Estado) -> Option<(String, trib::CadastroFiscal, Option<GrupoFiscal>)> {
    let s = store(ui);
    let id = e.editando.clone()?;
    let l = e.linhas.iter().find(|l| l.p.id == id)?;
    let grupo = usize::try_from(s.get_ed_grupo() - 1).ok().and_then(|i| e.grupos.get(i)).cloned();
    let origem = ORIGENS.get(s.get_ed_origem().max(0) as usize).map(|(c, _)| c.to_string()).unwrap_or_else(|| "0".into());
    let cad = trib::CadastroFiscal {
        nome: l.p.cadastro.nome.clone(),
        ncm: so_digitos(&s.get_ed_ncm()),
        cest: so_digitos(&s.get_ed_cest()),
        origem,
        tipo_item: Some(tipo_do_indice(s.get_ed_tipo())),
        grupo_id: grupo.as_ref().map(|g| g.id.clone()),
        cfop: l.p.cadastro.cfop.clone(),
    };
    Some((id, cad, grupo))
}

fn previa_edicao(ui: &AppWindow) {
    let s = store(ui);
    ESTADO.with(|e| {
        let e = e.borrow();
        let Some((_, cad, grupo)) = cadastro_da_edicao(ui, &e) else { return };
        let previa = match &grupo {
            Some(g) if !g.tipo_item.vendavel() => "Não sai em nota de venda (fica só no estoque).".to_string(),
            _ => {
                let t = trib::tributacao(e.regime(), &cad, grupo.as_ref());
                let icms = if e.regime() == Regime::Simples { "CSOSN" } else { "CST" };
                let mut txt = format!(
                    "Na nota: CFOP {} · origem {} · {icms} {} · PIS {} · COFINS {}",
                    t.cfop, t.origem, t.icms, t.pis_cst, t.cofins_cst
                );
                if let Some(c) = &t.cest {
                    txt.push_str(&format!(" · CEST {}", cest_fmt(c)));
                }
                if grupo.is_none() {
                    txt.push_str(" (regra antiga, sem grupo)");
                }
                txt
            }
        };
        let pendencias: Vec<SharedString> = trib::diagnosticar(e.regime(), &cad, grupo.as_ref())
            .into_iter()
            .filter(|p| p.codigo != "validacao" && p.codigo != "grupo")
            .map(|p| SharedString::from(p.mensagem))
            .collect();
        s.set_ed_previa(previa.into());
        s.set_ed_pendencias(modelo(pendencias));
    });
}

fn usar_sugestao(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    ESTADO.with(|e| {
        let e = e.borrow();
        let Some(l) = e.editando.as_ref().and_then(|id| e.linhas.iter().find(|l| &l.p.id == id)) else { return };
        let sug = &l.sugestao;
        s.set_ed_tipo(tipo_indice(sug.tipo_item));
        if let Some(i) = e.grupos.iter().position(|g| g.id == sug.grupo_id) {
            s.set_ed_grupo(i as i32 + 1);
        }
        if let Some(i) = sug.origem.as_ref().and_then(|o| ORIGENS.iter().position(|(c, _)| c == o)) {
            s.set_ed_origem(i as i32);
        }
        if let Some(c) = &sug.cest {
            s.set_ed_cest(c.clone().into());
        }
        if let Some(n) = sug.ncm.as_ref().filter(|_| !trib::ncm_valido(&s.get_ed_ncm())) {
            s.set_ed_ncm(n.clone().into());
        }
    });
    previa_edicao(&ui);
}

fn salvar_edicao(ctx: &AppCtx) {
    let Some(ui) = ctx.ui() else { return };
    let s = store(&ui);
    let Some((id, cad, grupo)) = ESTADO.with(|e| cadastro_da_edicao(&ui, &e.borrow())) else { return };
    let a = AlteracaoFiscal {
        product_id: id,
        tipo_item: cad.tipo_item,
        grupo_id: Some(grupo.map(|g| g.id).unwrap_or_default()),
        origem: Some(cad.origem),
        ncm: Some(cad.ncm),
        cest: Some(cad.cest),
        fonte: "Editado no Saneamento fiscal".into(),
        revisado: true,
    };
    let db = ctx.db.clone();
    let c = ctx.clone();
    ctx.spawn(async move { dbt::aplicar(&db, &[a]).await }, move |ui, r| {
        let s = store(ui);
        match r {
            Ok(_) => {
                s.set_ed_aberto(false);
                s.set_sn_aviso_erro(false);
                s.set_sn_aviso("Dados fiscais salvos.".into());
                abrir_saneamento(&c);
            }
            Err(e) => s.set_ed_erro(e.to_string().into()),
        }
    });
    s.set_ed_erro(SharedString::new());
}

// ---------- Planilha para o contador ----------

fn csv(campo: &str) -> String {
    let c = campo.replace('"', "\"\"");
    if c.contains(';') || c.contains('"') || c.contains('\n') {
        format!("\"{c}\"")
    } else {
        c
    }
}

fn planilha() -> String {
    ESTADO.with(|e| {
        let e = e.borrow();
        let regime = e.regime();
        let mut out = String::from("\u{feff}");
        out.push_str(
            "Código;Produto;Categoria;Tipo do item;Grupo tributário;Grupo conferido;CFOP;ICMS (CSOSN/CST);PIS;COFINS;NCM;CEST;Origem;Revisado;Pendências;Sugestão\n",
        );
        for l in &e.linhas {
            let cad = &l.p.cadastro;
            let grupo = e.grupo(cad.grupo_id.as_deref());
            let vende = grupo.is_none_or(|g| g.tipo_item.vendavel());
            let t = trib::tributacao(regime, cad, grupo);
            let pend: Vec<&str> = l.pendencias.iter().map(|p| p.mensagem.as_str()).collect();
            let sug = if l.mudanca.is_some() { format!("{} ({})", texto_sugestao(&e, l), l.sugestao.confianca.nome()) } else { String::new() };
            let campos = [
                l.p.codigo.clone(),
                cad.nome.clone(),
                l.p.categoria.clone(),
                cad.tipo_item.or(grupo.map(|g| g.tipo_item)).map(TipoItem::nome).unwrap_or("").to_string(),
                grupo.map(|g| g.nome.clone()).unwrap_or_else(|| "Sem grupo".into()),
                grupo.map(|g| if g.validado { "sim" } else { "não" }).unwrap_or("").to_string(),
                if vende { t.cfop.clone() } else { String::new() },
                if vende { t.icms.clone() } else { String::new() },
                if vende { t.pis_cst.clone() } else { String::new() },
                if vende { t.cofins_cst.clone() } else { String::new() },
                ncm_fmt(&cad.ncm),
                cest_fmt(&cad.cest),
                origem_nome(if cad.origem.trim().is_empty() { "0" } else { &cad.origem }),
                if l.p.revisado { "sim".into() } else { "não".into() },
                pend.join(" | "),
                sug,
            ];
            out.push_str(&campos.iter().map(|c| csv(c)).collect::<Vec<_>>().join(";"));
            out.push('\n');
        }
        out
    })
}

fn exportar(ctx: &AppCtx) {
    let conteudo = planilha();
    let nome = format!("Saneamento_fiscal_{}.csv", chrono::Local::now().format("%Y-%m-%d"));
    ctx.spawn(
        async move {
            let destino = tokio::task::spawn_blocking(move || super::arquivos::salvar("Salvar planilha fiscal", &nome)).await.ok().flatten();
            let Some(destino) = destino else { return Ok(None) };
            std::fs::write(&destino, conteudo.as_bytes()).map_err(|e| format!("Não foi possível salvar a planilha: {e}"))?;
            Ok::<_, String>(Some(destino))
        },
        |ui, r| {
            let s = store(ui);
            match r {
                Ok(Some(caminho)) => {
                    s.set_sn_aviso_erro(false);
                    s.set_sn_aviso(format!("Planilha salva em {}. Envie para o contador conferir os grupos.", caminho.display()).into());
                }
                Ok(None) => {}
                Err(e) => {
                    s.set_sn_aviso_erro(true);
                    s.set_sn_aviso(e.into());
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn produto(nome: &str, ean: &str, ncm: &str) -> ProdutoSaneamento {
        ProdutoSaneamento {
            id: "p1".into(),
            codigo: String::new(),
            ean: ean.into(),
            box_ean: String::new(),
            categoria: String::new(),
            preco: 10.0,
            estoque: 1.0,
            cadastro: trib::CadastroFiscal { nome: nome.into(), ncm: ncm.into(), ..Default::default() },
            fonte: String::new(),
            revisado: false,
            fatos: Default::default(),
            chave_compra: None,
        }
    }

    fn item(nome: &str, ean: Option<&str>, ncm: &str) -> ItemXml {
        ItemXml { nome: nome.into(), ean: ean.map(str::to_string), ncm: Some(ncm.into()), ..Default::default() }
    }

    #[test]
    fn acha_o_item_pelo_ean_nome_ou_ncm() {
        let itens = vec![
            item("CERVEJA HEINEKEN LN 330ML CX24", Some("07891234567895"), "22030000"),
            item("REFRIGERANTE COCA COLA LATA 350ML", None, "22021000"),
            item("AGUA MINERAL 500ML", None, "22011000"),
        ];
        assert_eq!(item_do_produto(&itens, &produto("Heineken", "7891234567895", "")).unwrap().nome, itens[0].nome);
        assert_eq!(item_do_produto(&itens, &produto("Coca Cola Lata", "", "")).unwrap().nome, itens[1].nome);
        assert_eq!(item_do_produto(&itens, &produto("Água s/ gás", "", "22011000")).unwrap().nome, itens[2].nome);
        assert!(item_do_produto(&itens, &produto("Porção", "", "")).is_none());
    }

    #[test]
    fn formatos() {
        assert_eq!(ncm_fmt("22030000"), "2203.00.00");
        assert_eq!(cest_fmt("302100"), "03.021.00");
        assert_eq!(csv("a;b"), "\"a;b\"");
        assert_eq!(origem_nome("2"), "2 — Estrangeira, comprada no Brasil");
    }

    #[test]
    fn mudanca_so_com_diferenca() {
        let grupos = trib::grupos_padrao();
        let mut p = produto("Heineken", "", "22030000");
        p.fatos.vendido = true;
        p.fatos.compra = Some(trib::ItemCompra {
            descricao_nota: "NF-e 1".into(),
            ncm: "22030000".into(),
            cest: "0302100".into(),
            cfop: "5405".into(),
            origem: "0".into(),
            icms: "500".into(),
            pis_cst: "04".into(),
            ..Default::default()
        });
        let s = trib::classificar(&p.fatos);
        let m = mudanca(&p, &s, &grupos).unwrap();
        assert_eq!(m.grupo_id.as_deref(), Some(trib::grupo_padrao::BEBIDAS_FRIAS_ST));
        assert_eq!(m.cest.as_deref(), Some("0302100"));
        assert!(m.ncm.is_none()); // NCM do cadastro é válido
        assert!(m.fonte.contains("NF-e 1"));
        // Cadastro já igual à sugestão: nada a mudar
        p.cadastro.grupo_id = Some(trib::grupo_padrao::BEBIDAS_FRIAS_ST.into());
        p.cadastro.tipo_item = Some(TipoItem::Revenda);
        p.cadastro.cest = "0302100".into();
        p.cadastro.origem = "0".into();
        assert!(mudanca(&p, &s, &grupos).is_none());
    }
}
