//! Motor fiscal dos produtos: tipo do item, grupos tributários, os códigos que vão para a nota
//! (CFOP, origem, CST/CSOSN do ICMS, CST de PIS/COFINS, CEST), o diagnóstico do cadastro e o
//! classificador que sugere tudo isso a partir da nota de compra do fornecedor, da ficha técnica e do NCM.
//!
//! Nada aqui acessa banco ou rede. Regras de propósito:
//! - **Nenhum dado fiscal é inventado.** O classificador só sugere, sempre dizendo de onde veio a sugestão
//!   (nota do fornecedor, ficha técnica, NCM, nome) e com que confiança; quem confirma é o operador.
//! - A tributação de cada grupo é configurável e nasce marcada como "não validada": os grupos padrão são um
//!   ponto de partida para o contador conferir, não uma orientação tributária.
//! - Produto sem grupo continua saindo como antes (regra antiga por CFOP), só que o CFOP copiado da nota do
//!   fornecedor (interestadual 6xxx, por exemplo) é convertido no CFOP de venda interna equivalente.

use serde::{Deserialize, Serialize};

use crate::fiscal_doc::sanitize_cest;

// ============================================================
// Regime, tipo do item e origem
// ============================================================

/// Regime tributário do emitente, pelo CRT da configuração fiscal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Regime {
    /// CRT 1, 2 ou 4 (Simples Nacional, excesso de sublimite e MEI): ICMS pelo CSOSN.
    Simples,
    /// CRT 3 (Lucro Presumido ou Real): ICMS pelo CST.
    Normal,
}

impl Regime {
    pub fn do_crt(crt: &str) -> Self {
        if crt.trim() == "3" {
            Regime::Normal
        } else {
            Regime::Simples
        }
    }
}

/// O que o produto é para o estoque e para a nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TipoItem {
    /// Comprado pronto e vendido como veio (cerveja, refrigerante, petisco embalado).
    #[default]
    Revenda,
    /// Feito no bar (pratos, porções, drinks): tem ficha técnica com os insumos.
    Producao,
    /// Ingrediente das receitas, não é vendido sozinho.
    Insumo,
    /// Material do dia a dia (descartáveis, limpeza): não é vendido nem entra em receita.
    UsoConsumo,
}

impl TipoItem {
    pub const TODOS: [TipoItem; 4] = [TipoItem::Revenda, TipoItem::Producao, TipoItem::Insumo, TipoItem::UsoConsumo];

    /// Valor gravado no banco.
    pub fn codigo(self) -> &'static str {
        match self {
            TipoItem::Revenda => "REVENDA",
            TipoItem::Producao => "PRODUCAO",
            TipoItem::Insumo => "INSUMO",
            TipoItem::UsoConsumo => "USO_CONSUMO",
        }
    }

    pub fn do_codigo(codigo: &str) -> Option<Self> {
        TipoItem::TODOS.into_iter().find(|t| t.codigo().eq_ignore_ascii_case(codigo.trim()))
    }

    pub fn nome(self) -> &'static str {
        match self {
            TipoItem::Revenda => "Revenda",
            TipoItem::Producao => "Produção própria",
            TipoItem::Insumo => "Insumo",
            TipoItem::UsoConsumo => "Uso e consumo",
        }
    }

    /// Pode sair em NFC-e/NF-e de venda.
    pub fn vendavel(self) -> bool {
        matches!(self, TipoItem::Revenda | TipoItem::Producao)
    }
}

/// Origem da mercadoria (primeiro dígito do CST do ICMS), com o nome curto para as telas.
pub const ORIGENS: [(&str, &str); 9] = [
    ("0", "Nacional"),
    ("1", "Estrangeira, importação direta"),
    ("2", "Estrangeira, comprada no Brasil"),
    ("3", "Nacional, mais de 40% importado"),
    ("4", "Nacional, processo produtivo básico"),
    ("5", "Nacional, até 40% importado"),
    ("6", "Estrangeira direta, sem similar (CAMEX)"),
    ("7", "Estrangeira no Brasil, sem similar (CAMEX)"),
    ("8", "Nacional, mais de 70% importado"),
];

pub fn origem_valida(origem: &str) -> bool {
    ORIGENS.iter().any(|(c, _)| *c == origem.trim())
}

/// Origem a usar na revenda de uma mercadoria comprada com a origem `da_compra`: quem importou direto
/// (1 ou 6) foi o fornecedor; para o bar a mercadoria é estrangeira adquirida no mercado interno (2 ou 7).
pub fn origem_na_revenda(da_compra: &str) -> Option<String> {
    let o = da_compra.trim();
    if !origem_valida(o) {
        return None;
    }
    Some(
        match o {
            "1" => "2",
            "6" => "7",
            outro => outro,
        }
        .to_string(),
    )
}

fn so_digitos(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// NCM com 8 dígitos (o que a SEFAZ aceita).
pub fn ncm_valido(ncm: &str) -> bool {
    let d = so_digitos(ncm);
    d.len() == 8 && d != "00000000"
}

// ============================================================
// Grupos tributários
// ============================================================

/// Grupo tributário: a tributação de saída de um conjunto de produtos parecidos.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GrupoFiscal {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    pub tipo_item: TipoItem,
    /// CFOP da venda (5102, 5405, 5101…). Vazio em grupos que não são vendidos.
    pub cfop: String,
    /// ICMS no Simples Nacional (102, 500…).
    pub csosn: String,
    /// ICMS no regime normal (00, 60…).
    pub cst_icms: String,
    /// Alíquota do ICMS no regime normal, quando o CST cobra o imposto na venda (00, 20).
    pub aliquota_icms: Option<f64>,
    pub pis_cst: String,
    pub cofins_cst: String,
    /// ICMS já recolhido antes por substituição tributária.
    pub substituicao: bool,
    /// PIS/COFINS monofásico (recolhido pelo fabricante; a revenda tem alíquota zero).
    pub monofasico: bool,
    /// O CEST é obrigatório na nota (mercadorias com substituição tributária).
    pub exige_cest: bool,
    /// O contador conferiu a tributação deste grupo.
    pub validado: bool,
    /// Classificação tributária do IBS/CBS (cClassTrib, 6 dígitos) dos produtos do grupo. Vazio = a padrão do
    /// estabelecimento, das Configurações Fiscais.
    #[serde(default)]
    pub cclasstrib: String,
}

impl GrupoFiscal {
    /// CST/CSOSN do ICMS para o regime.
    pub fn icms(&self, regime: Regime) -> &str {
        match regime {
            Regime::Simples => &self.csosn,
            Regime::Normal => &self.cst_icms,
        }
    }
}

/// Ids dos grupos que o sistema cria na primeira abertura (o classificador sugere por eles).
pub mod grupo_padrao {
    pub const BEBIDAS_FRIAS_ST: &str = "grp-bebidas-frias-st";
    pub const REVENDA_ST: &str = "grp-revenda-st";
    pub const REVENDA: &str = "grp-revenda";
    pub const PRODUCAO: &str = "grp-producao";
    pub const INSUMO: &str = "grp-insumo";
    pub const USO_CONSUMO: &str = "grp-uso-consumo";
}

/// Grupos iniciais. São um ponto de partida para o contador conferir (todos nascem `validado = false`):
/// os códigos de PIS/COFINS dos grupos sem monofásico repetem o que o sistema já mandava (07).
pub fn grupos_padrao() -> Vec<GrupoFiscal> {
    use grupo_padrao::*;
    let g = |id: &str, nome: &str, descricao: &str, tipo: TipoItem| GrupoFiscal {
        id: id.into(),
        nome: nome.into(),
        descricao: descricao.into(),
        tipo_item: tipo,
        ..Default::default()
    };
    vec![
        GrupoFiscal {
            cfop: "5405".into(),
            csosn: "500".into(),
            cst_icms: "60".into(),
            pis_cst: "04".into(),
            cofins_cst: "04".into(),
            substituicao: true,
            monofasico: true,
            exige_cest: true,
            ..g(
                BEBIDAS_FRIAS_ST,
                "Bebidas frias com ST",
                "Cerveja, chope, refrigerante, água e energético comprados com ICMS-ST retido. PIS/COFINS monofásico (04).",
                TipoItem::Revenda,
            )
        },
        GrupoFiscal {
            cfop: "5405".into(),
            csosn: "500".into(),
            cst_icms: "60".into(),
            pis_cst: "07".into(),
            cofins_cst: "07".into(),
            substituicao: true,
            exige_cest: true,
            ..g(
                REVENDA_ST,
                "Revenda com ST",
                "Destilados, vinhos, tabacaria e outras mercadorias compradas com ICMS-ST retido.",
                TipoItem::Revenda,
            )
        },
        GrupoFiscal {
            cfop: "5102".into(),
            csosn: "102".into(),
            cst_icms: "00".into(),
            pis_cst: "07".into(),
            cofins_cst: "07".into(),
            ..g(REVENDA, "Revenda sem ST", "Mercadorias compradas prontas, sem substituição tributária.", TipoItem::Revenda)
        },
        GrupoFiscal {
            cfop: "5101".into(),
            csosn: "102".into(),
            cst_icms: "00".into(),
            pis_cst: "07".into(),
            cofins_cst: "07".into(),
            ..g(
                PRODUCAO,
                "Produção própria",
                "Pratos, porções e drinks feitos no bar. CFOP 5101 (produção do estabelecimento); o contador pode preferir 5102.",
                TipoItem::Producao,
            )
        },
        g(INSUMO, "Insumos", "Ingredientes das receitas. Não saem em nota de venda.", TipoItem::Insumo),
        g(USO_CONSUMO, "Uso e consumo", "Descartáveis, limpeza e material do dia a dia. Não saem em nota de venda.", TipoItem::UsoConsumo),
    ]
}

// ============================================================
// Tributação de um item da nota
// ============================================================

/// Dados fiscais gravados no produto.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CadastroFiscal {
    pub nome: String,
    pub ncm: String,
    pub cest: String,
    /// Vazio = ainda não informada (vale "0").
    pub origem: String,
    pub tipo_item: Option<TipoItem>,
    pub grupo_id: Option<String>,
    /// CFOP antigo do cadastro (muitas vezes copiado da nota do fornecedor). Só vale sem grupo.
    pub cfop: String,
}

/// O que vai na nota para um item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tributacao {
    pub cfop: String,
    pub origem: String,
    /// CSOSN (Simples) ou CST (regime normal).
    pub icms: String,
    pub aliquota_icms: Option<f64>,
    pub pis_cst: String,
    pub cofins_cst: String,
    pub cest: Option<String>,
}

/// CFOP de venda interna para um produto sem grupo, a partir do CFOP gravado no cadastro (que pode ter
/// vindo da nota do fornecedor): interestadual vira interno, compra com ST vira 5405, vazio vira 5102.
pub fn cfop_venda_sem_grupo(cfop: &str) -> String {
    let c = so_digitos(cfop);
    match c.as_str() {
        "" => "5102".into(),
        "5401" | "5402" | "5403" | "5405" | "6401" | "6402" | "6403" | "6404" => "5405".into(),
        _ if c.len() == 4 && c.starts_with('6') => format!("5{}", &c[1..]),
        _ => c,
    }
}

/// CFOP de venda para outro estado (NF-e a cliente de fora do estado): 5405 vira 6404 (mercadoria com ST
/// já retida), os outros 5xxx viram 6xxx.
pub fn cfop_interestadual(cfop: &str) -> String {
    let c = so_digitos(cfop);
    match c.as_str() {
        "5405" => "6404".into(),
        _ if c.len() == 4 && c.starts_with('5') => format!("6{}", &c[1..]),
        _ => c,
    }
}

/// ICMS da regra antiga (produto sem grupo): por CFOP e regime, como o sistema sempre fez.
pub fn icms_sem_grupo(regime: Regime, cfop: &str) -> &'static str {
    match (regime, cfop == "5405") {
        (Regime::Normal, true) => "60",
        (Regime::Normal, false) => "00",
        (Regime::Simples, true) => "500",
        (Regime::Simples, false) => "102",
    }
}

/// Códigos da nota para o produto. Sem grupo: a regra antiga (CFOP do cadastro, PIS/COFINS 07).
pub fn tributacao(regime: Regime, cad: &CadastroFiscal, grupo: Option<&GrupoFiscal>) -> Tributacao {
    let origem = if origem_valida(&cad.origem) { cad.origem.trim().to_string() } else { "0".into() };
    let cest = sanitize_cest(&cad.cest);
    match grupo {
        Some(g) => Tributacao {
            cfop: so_digitos(&g.cfop),
            origem,
            icms: g.icms(regime).to_string(),
            aliquota_icms: (regime == Regime::Normal && matches!(g.cst_icms.as_str(), "00" | "20"))
                .then_some(g.aliquota_icms)
                .flatten(),
            pis_cst: g.pis_cst.clone(),
            cofins_cst: g.cofins_cst.clone(),
            cest,
        },
        None => {
            let cfop = cfop_venda_sem_grupo(&cad.cfop);
            Tributacao {
                icms: icms_sem_grupo(regime, &cfop).into(),
                cfop,
                origem,
                aliquota_icms: None,
                pis_cst: "07".into(),
                cofins_cst: "07".into(),
                cest,
            }
        }
    }
}

// ============================================================
// Diagnóstico do cadastro
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Gravidade {
    /// Só um lembrete (ex.: grupo ainda não conferido pelo contador).
    Aviso,
    /// Impede a emissão da nota com este produto.
    Bloqueia,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pendencia {
    pub gravidade: Gravidade,
    /// Código estável para filtros (ex.: "ncm", "cest", "grupo").
    pub codigo: &'static str,
    pub mensagem: String,
}

fn pendencia(gravidade: Gravidade, codigo: &'static str, mensagem: impl Into<String>) -> Pendencia {
    Pendencia { gravidade, codigo, mensagem: mensagem.into() }
}

/// Problemas do cadastro fiscal de um produto, do mais grave para o mais leve.
pub fn diagnosticar(regime: Regime, cad: &CadastroFiscal, grupo: Option<&GrupoFiscal>) -> Vec<Pendencia> {
    use Gravidade::*;
    let mut p = Vec::new();
    let tipo = grupo.map(|g| g.tipo_item).or(cad.tipo_item).unwrap_or_default();
    let vendavel = tipo.vendavel();

    if vendavel {
        if so_digitos(&cad.ncm).is_empty() {
            p.push(pendencia(Bloqueia, "ncm", "Sem NCM: a nota não pode ser emitida."));
        } else if !ncm_valido(&cad.ncm) {
            p.push(pendencia(Bloqueia, "ncm", format!("NCM \"{}\" inválido: precisa ter 8 dígitos.", cad.ncm.trim())));
        }
    }
    match grupo {
        None => {
            if cad.grupo_id.as_deref().is_some_and(|g| !g.is_empty()) {
                p.push(pendencia(Aviso, "grupo", "O grupo tributário do produto foi excluído; sai pela regra antiga."));
            } else {
                p.push(pendencia(Aviso, "grupo", "Sem grupo tributário: sai pela regra antiga (CFOP do cadastro, PIS/COFINS 07)."));
            }
            let c = so_digitos(&cad.cfop);
            if c.len() == 4 && c.starts_with('6') {
                p.push(pendencia(
                    Aviso,
                    "cfop",
                    format!("CFOP {c} do cadastro é interestadual (veio da nota do fornecedor); na venda sai {}.", cfop_venda_sem_grupo(&c)),
                ));
            }
        }
        Some(g) => {
            if !g.tipo_item.vendavel() {
                p.push(pendencia(
                    Bloqueia,
                    "tipo",
                    format!("{} não é vendido: o grupo \"{}\" não sai em nota de venda.", g.tipo_item.nome(), g.nome),
                ));
            } else {
                if so_digitos(&g.cfop).len() != 4 {
                    p.push(pendencia(Bloqueia, "cfop", format!("O grupo \"{}\" está sem CFOP de venda.", g.nome)));
                }
                if g.icms(regime).trim().is_empty() {
                    let nome = if regime == Regime::Simples { "CSOSN" } else { "CST do ICMS" };
                    p.push(pendencia(Bloqueia, "icms", format!("O grupo \"{}\" está sem {nome}.", g.nome)));
                }
                if regime == Regime::Normal && matches!(g.cst_icms.as_str(), "00" | "20") && g.aliquota_icms.is_none() {
                    p.push(pendencia(Bloqueia, "icms", format!("O grupo \"{}\" cobra ICMS (CST {}) mas está sem alíquota.", g.nome, g.cst_icms)));
                }
                if g.pis_cst.trim().is_empty() || g.cofins_cst.trim().is_empty() {
                    p.push(pendencia(Bloqueia, "pis", format!("O grupo \"{}\" está sem o CST de PIS/COFINS.", g.nome)));
                }
                if g.exige_cest && sanitize_cest(&cad.cest).is_none() {
                    p.push(pendencia(Bloqueia, "cest", format!("Sem CEST: obrigatório no grupo \"{}\" (substituição tributária).", g.nome)));
                }
            }
            if let Some(t) = cad.tipo_item.filter(|t| *t != g.tipo_item) {
                p.push(pendencia(
                    Aviso,
                    "tipo",
                    format!("O produto está como {} mas o grupo \"{}\" é de {}.", t.nome(), g.nome, g.tipo_item.nome()),
                ));
            }
            if !g.validado {
                p.push(pendencia(Aviso, "validacao", format!("O grupo \"{}\" ainda não foi conferido pelo contador.", g.nome)));
            }
        }
    }
    if !cad.origem.trim().is_empty() && !origem_valida(&cad.origem) {
        p.push(pendencia(Aviso, "origem", format!("Origem \"{}\" inválida; sai como 0 (nacional).", cad.origem.trim())));
    }
    if !so_digitos(&cad.cest).is_empty() && sanitize_cest(&cad.cest).is_none() {
        p.push(pendencia(Aviso, "cest", format!("CEST \"{}\" inválido: precisa ter 7 dígitos.", cad.cest.trim())));
    }
    p.sort_by(|a, b| b.gravidade.cmp(&a.gravidade));
    p
}

/// Primeiro problema que impede a emissão, para a mensagem de erro da nota.
pub fn bloqueio_emissao(regime: Regime, cad: &CadastroFiscal, grupo: Option<&GrupoFiscal>) -> Option<String> {
    diagnosticar(regime, cad, grupo)
        .into_iter()
        .find(|p| p.gravidade == Gravidade::Bloqueia)
        .map(|p| format!("{}: {}", if cad.nome.trim().is_empty() { "Produto" } else { cad.nome.trim() }, p.mensagem))
}

// ============================================================
// Classificador
// ============================================================

/// Um item da última nota de compra do produto (lido do XML do fornecedor).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemCompra {
    /// "NF-e 1234 de Distribuidora X" para mostrar de onde veio a sugestão.
    pub descricao_nota: String,
    pub ncm: String,
    pub cest: String,
    pub cfop: String,
    pub origem: String,
    /// CST (regime normal) ou CSOSN (Simples) do ICMS do fornecedor.
    pub icms: String,
    /// ICMS-ST destacado ou retido anteriormente (vICMSST, vICMSSTRet) > 0.
    pub tem_valor_st: bool,
    pub pis_cst: String,
}

impl ItemCompra {
    /// O fornecedor vendeu com o ICMS da substituição tributária já recolhido.
    pub fn substituicao(&self) -> bool {
        let cfop = so_digitos(&self.cfop);
        self.tem_valor_st
            || matches!(cfop.as_str(), "5401" | "5402" | "5403" | "5405" | "6401" | "6402" | "6403" | "6404")
            || matches!(self.icms.trim(), "10" | "30" | "60" | "70" | "201" | "202" | "203" | "500")
    }

    /// PIS/COFINS monofásico pelo CST do fornecedor (02: fabricante, alíquota diferenciada;
    /// 04: revenda de monofásico, alíquota zero).
    pub fn monofasico(&self) -> bool {
        matches!(self.pis_cst.trim(), "02" | "04")
    }
}

/// O que se sabe de um produto para classificá-lo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FatosProduto {
    pub nome: String,
    pub categoria: String,
    pub ncm: String,
    /// Tem ficha técnica (é feito no bar a partir de outros produtos).
    pub tem_composicao: bool,
    /// Aparece como ingrediente na ficha técnica de outro produto.
    pub usado_como_insumo: bool,
    /// Ativo e com preço de venda.
    pub vendido: bool,
    /// Praça do KDS: "KITCHEN" (cozinha) ou "BAR".
    pub estacao: String,
    pub compra: Option<ItemCompra>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Confianca {
    Baixa,
    Media,
    Alta,
}

impl Confianca {
    pub fn nome(self) -> &'static str {
        match self {
            Confianca::Baixa => "baixa",
            Confianca::Media => "média",
            Confianca::Alta => "alta",
        }
    }
}

/// Sugestão do classificador, com o motivo de cada parte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Classificacao {
    pub tipo_item: TipoItem,
    pub substituicao: Option<bool>,
    pub monofasico: Option<bool>,
    /// Id de um dos [`grupo_padrao`].
    pub grupo_id: &'static str,
    pub origem: Option<String>,
    pub ncm: Option<String>,
    pub cest: Option<String>,
    /// A confiança da parte mais fraca da sugestão.
    pub confianca: Confianca,
    /// Frases curtas com a origem de cada conclusão ("NF-e 1234: ICMS-ST retido (CSOSN 500)").
    pub motivos: Vec<String>,
}

/// Palavras de materiais de uso e consumo (descartáveis, limpeza, gás).
const USO_CONSUMO: [&str; 18] = [
    "descartavel",
    "guardanapo",
    "canudo",
    "copo plastico",
    "copo descart",
    "detergente",
    "sabao",
    "desinfetante",
    "agua sanitaria",
    "papel toalha",
    "papel higienico",
    "saco de lixo",
    "saco lixo",
    "esponja",
    "alcool 70",
    "luva",
    "bobina",
    "gas de cozinha",
];

fn sem_acento(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect()
}

/// Bebida pelo NCM: (água/refrigerante/cerveja = bebida fria, destilado/vinho).
fn bebida_pelo_ncm(ncm: &str) -> Option<bool> {
    let d = so_digitos(ncm);
    if d.len() < 4 {
        return None;
    }
    match &d[..4] {
        "2201" | "2202" | "2203" => Some(true),
        "2204" | "2205" | "2206" | "2207" | "2208" => Some(false),
        _ => None,
    }
}

/// Sugere o tipo do item, a substituição tributária, o monofásico, a origem e o grupo tributário.
pub fn classificar(f: &FatosProduto) -> Classificacao {
    use Confianca::*;
    let mut motivos = Vec::new();
    let nome = sem_acento(&format!("{} {}", f.nome, f.categoria));
    let parece_uso_consumo = USO_CONSUMO.iter().any(|p| nome.contains(p));

    // Tipo do item
    let (tipo, conf_tipo) = if f.tem_composicao {
        motivos.push("Tem ficha técnica: é feito no bar.".to_string());
        (TipoItem::Producao, Alta)
    } else if f.usado_como_insumo && !f.vendido {
        motivos.push("É ingrediente de outros produtos e não é vendido sozinho.".to_string());
        (TipoItem::Insumo, Alta)
    } else if parece_uso_consumo {
        motivos.push("O nome indica material de uso e consumo (descartáveis, limpeza).".to_string());
        (TipoItem::UsoConsumo, if f.vendido { Baixa } else { Media })
    } else if let Some(c) = &f.compra {
        motivos.push(format!("Comprado pronto ({}).", c.descricao_nota));
        (TipoItem::Revenda, if f.vendido { Alta } else { Media })
    } else if f.estacao.eq_ignore_ascii_case("KITCHEN") {
        motivos.push("Preparado na cozinha (praça do KDS) e sem nota de compra.".to_string());
        (TipoItem::Producao, Media)
    } else if f.usado_como_insumo {
        motivos.push("É ingrediente de outros produtos.".to_string());
        (TipoItem::Insumo, Baixa)
    } else {
        motivos.push("Sem nota de compra nem ficha técnica: considerado revenda.".to_string());
        (TipoItem::Revenda, Baixa)
    };

    // Substituição tributária e monofásico: pela nota do fornecedor; sem nota, uma pista pelo NCM
    let bebida = bebida_pelo_ncm(f.compra.as_ref().map(|c| c.ncm.as_str()).filter(|n| !n.is_empty()).unwrap_or(&f.ncm));
    let (substituicao, monofasico, conf_trib) = match (&f.compra, tipo) {
        (Some(c), TipoItem::Revenda) => {
            let st = c.substituicao();
            if st {
                let detalhe = if c.icms.trim().is_empty() { format!("CFOP {}", c.cfop) } else { format!("ICMS {}", c.icms.trim()) };
                motivos.push(format!("{}: ICMS-ST já retido pelo fornecedor ({detalhe}).", c.descricao_nota));
            } else {
                motivos.push(format!("{}: sem substituição tributária.", c.descricao_nota));
            }
            let mono = if c.pis_cst.trim().is_empty() {
                bebida.filter(|fria| *fria).map(|_| {
                    motivos.push("NCM de bebida fria (água, refrigerante, cerveja): PIS/COFINS monofásico.".to_string());
                    true
                })
            } else {
                let m = c.monofasico();
                if m {
                    motivos.push(format!("{}: PIS/COFINS monofásico (CST {}).", c.descricao_nota, c.pis_cst.trim()));
                }
                Some(m)
            };
            (Some(st), mono, if mono.is_some() || !st { Alta } else { Media })
        }
        (None, TipoItem::Revenda) => match bebida {
            Some(fria) => {
                motivos.push(
                    "NCM de bebida: costuma ser comprada com ICMS-ST. Confirme na próxima nota do fornecedor.".to_string(),
                );
                if fria {
                    motivos.push("NCM de bebida fria (água, refrigerante, cerveja): PIS/COFINS monofásico.".to_string());
                }
                (Some(true), Some(fria), Baixa)
            }
            None => (None, None, Baixa),
        },
        _ => (None, None, Alta),
    };

    let grupo_id = match tipo {
        TipoItem::Revenda => match (substituicao, monofasico) {
            (Some(true), Some(true)) => grupo_padrao::BEBIDAS_FRIAS_ST,
            (Some(true), _) => grupo_padrao::REVENDA_ST,
            _ => grupo_padrao::REVENDA,
        },
        TipoItem::Producao => grupo_padrao::PRODUCAO,
        TipoItem::Insumo => grupo_padrao::INSUMO,
        TipoItem::UsoConsumo => grupo_padrao::USO_CONSUMO,
    };

    // NCM, CEST e origem da nota do fornecedor
    let compra = f.compra.as_ref();
    let ncm = compra.map(|c| so_digitos(&c.ncm)).filter(|n| ncm_valido(n));
    if let (Some(n), true) = (&ncm, ncm_valido(&f.ncm)) {
        if *n != so_digitos(&f.ncm) {
            motivos.push(format!("NCM do cadastro ({}) é diferente do NCM da nota ({n}).", so_digitos(&f.ncm)));
        }
    }
    let cest = compra.and_then(|c| sanitize_cest(&c.cest));
    let origem = compra.and_then(|c| origem_na_revenda(&c.origem));

    Classificacao {
        tipo_item: tipo,
        substituicao,
        monofasico,
        grupo_id,
        origem,
        ncm,
        cest,
        confianca: conf_tipo.min(conf_trib),
        motivos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grupo(id: &str) -> GrupoFiscal {
        grupos_padrao().into_iter().find(|g| g.id == id).unwrap()
    }

    fn compra(cfop: &str, icms: &str, pis: &str) -> ItemCompra {
        ItemCompra {
            descricao_nota: "NF-e 10 de Distribuidora".into(),
            ncm: "22030000".into(),
            cest: "0302100".into(),
            cfop: cfop.into(),
            origem: "0".into(),
            icms: icms.into(),
            tem_valor_st: false,
            pis_cst: pis.into(),
        }
    }

    #[test]
    fn regime_pelo_crt() {
        assert_eq!(Regime::do_crt("3"), Regime::Normal);
        assert_eq!(Regime::do_crt("1"), Regime::Simples);
        assert_eq!(Regime::do_crt(""), Regime::Simples);
        assert_eq!(Regime::do_crt("4"), Regime::Simples);
    }

    #[test]
    fn tipo_item_ida_e_volta() {
        for t in TipoItem::TODOS {
            assert_eq!(TipoItem::do_codigo(t.codigo()), Some(t));
        }
        assert_eq!(TipoItem::do_codigo("xx"), None);
        assert!(TipoItem::Producao.vendavel());
        assert!(!TipoItem::Insumo.vendavel());
    }

    #[test]
    fn origem_da_revenda() {
        assert_eq!(origem_na_revenda("1").as_deref(), Some("2"));
        assert_eq!(origem_na_revenda("6").as_deref(), Some("7"));
        assert_eq!(origem_na_revenda("0").as_deref(), Some("0"));
        assert_eq!(origem_na_revenda("9"), None);
    }

    #[test]
    fn cfop_sem_grupo_vira_venda_interna() {
        assert_eq!(cfop_venda_sem_grupo(""), "5102");
        assert_eq!(cfop_venda_sem_grupo("6102"), "5102");
        assert_eq!(cfop_venda_sem_grupo("6403"), "5405");
        assert_eq!(cfop_venda_sem_grupo("5.405"), "5405");
        assert_eq!(cfop_venda_sem_grupo("5101"), "5101");
    }

    #[test]
    fn cfop_para_outro_estado() {
        assert_eq!(cfop_interestadual("5102"), "6102");
        assert_eq!(cfop_interestadual("5405"), "6404");
        assert_eq!(cfop_interestadual("5101"), "6101");
        assert_eq!(cfop_interestadual("6102"), "6102");
    }

    #[test]
    fn sem_grupo_mantem_a_regra_antiga() {
        let cad = CadastroFiscal { ncm: "22030000".into(), cfop: "5405".into(), ..Default::default() };
        let t = tributacao(Regime::Simples, &cad, None);
        assert_eq!((t.cfop.as_str(), t.icms.as_str(), t.pis_cst.as_str(), t.origem.as_str()), ("5405", "500", "07", "0"));
        let t = tributacao(Regime::Normal, &CadastroFiscal { cfop: "6102".into(), ..cad }, None);
        assert_eq!((t.cfop.as_str(), t.icms.as_str()), ("5102", "00"));
    }

    #[test]
    fn com_grupo_usa_o_grupo() {
        let g = grupo(grupo_padrao::BEBIDAS_FRIAS_ST);
        let cad = CadastroFiscal { ncm: "22030000".into(), cest: "302100".into(), origem: "2".into(), cfop: "6102".into(), ..Default::default() };
        let t = tributacao(Regime::Simples, &cad, Some(&g));
        assert_eq!(t.cfop, "5405");
        assert_eq!(t.icms, "500");
        assert_eq!(t.pis_cst, "04");
        assert_eq!(t.origem, "2");
        assert_eq!(t.cest.as_deref(), Some("0302100"));
        assert_eq!(tributacao(Regime::Normal, &cad, Some(&g)).icms, "60");
    }

    #[test]
    fn aliquota_so_no_regime_normal_tributado() {
        let mut g = grupo(grupo_padrao::REVENDA);
        g.aliquota_icms = Some(19.0);
        let cad = CadastroFiscal { ncm: "21069090".into(), ..Default::default() };
        assert_eq!(tributacao(Regime::Normal, &cad, Some(&g)).aliquota_icms, Some(19.0));
        assert_eq!(tributacao(Regime::Simples, &cad, Some(&g)).aliquota_icms, None);
    }

    #[test]
    fn diagnostico_bloqueia_o_que_a_sefaz_rejeitaria() {
        let g = grupo(grupo_padrao::BEBIDAS_FRIAS_ST);
        let cad = CadastroFiscal { nome: "Cerveja".into(), ncm: "2203".into(), ..Default::default() };
        let p = diagnosticar(Regime::Simples, &cad, Some(&g));
        assert!(p.iter().any(|p| p.codigo == "ncm" && p.gravidade == Gravidade::Bloqueia));
        assert!(p.iter().any(|p| p.codigo == "cest" && p.gravidade == Gravidade::Bloqueia));
        assert!(p.iter().any(|p| p.codigo == "validacao" && p.gravidade == Gravidade::Aviso));
        assert_eq!(p[0].gravidade, Gravidade::Bloqueia);
        assert!(bloqueio_emissao(Regime::Simples, &cad, Some(&g)).unwrap().starts_with("Cerveja: "));
    }

    #[test]
    fn insumo_nao_sai_em_nota() {
        let g = grupo(grupo_padrao::INSUMO);
        let cad = CadastroFiscal { nome: "Limão".into(), ..Default::default() };
        let p = diagnosticar(Regime::Simples, &cad, Some(&g));
        assert!(p.iter().any(|p| p.codigo == "tipo" && p.gravidade == Gravidade::Bloqueia));
        // insumo não precisa de NCM para ficar no estoque
        assert!(!p.iter().any(|p| p.codigo == "ncm"));
    }

    #[test]
    fn regime_normal_sem_aliquota_bloqueia() {
        let g = grupo(grupo_padrao::REVENDA);
        let cad = CadastroFiscal { ncm: "21069090".into(), ..Default::default() };
        assert!(bloqueio_emissao(Regime::Normal, &cad, Some(&g)).is_some());
        let mut com = g.clone();
        com.validado = true;
        assert!(bloqueio_emissao(Regime::Simples, &cad, Some(&com)).is_none());
    }

    #[test]
    fn sem_grupo_so_avisa() {
        let cad = CadastroFiscal { ncm: "22030000".into(), cfop: "6102".into(), ..Default::default() };
        let p = diagnosticar(Regime::Simples, &cad, None);
        assert!(p.iter().all(|p| p.gravidade == Gravidade::Aviso));
        assert!(p.iter().any(|p| p.codigo == "cfop"));
    }

    #[test]
    fn st_pela_nota_do_fornecedor() {
        assert!(compra("5405", "", "").substituicao());
        assert!(compra("6102", "500", "").substituicao());
        assert!(compra("5102", "60", "").substituicao());
        assert!(!compra("5102", "102", "").substituicao());
        let mut c = compra("5102", "00", "");
        c.tem_valor_st = true;
        assert!(c.substituicao());
        assert!(compra("5405", "500", "04").monofasico());
        assert!(!compra("5405", "500", "01").monofasico());
    }

    #[test]
    fn cerveja_com_nota_vai_para_bebidas_frias_st() {
        let f = FatosProduto {
            nome: "Heineken Long Neck".into(),
            ncm: "22030000".into(),
            vendido: true,
            estacao: "BAR".into(),
            compra: Some(ItemCompra { origem: "1".into(), ..compra("5405", "500", "04") }),
            ..Default::default()
        };
        let c = classificar(&f);
        assert_eq!(c.tipo_item, TipoItem::Revenda);
        assert_eq!(c.grupo_id, grupo_padrao::BEBIDAS_FRIAS_ST);
        assert_eq!(c.confianca, Confianca::Alta);
        assert_eq!(c.origem.as_deref(), Some("2"));
        assert_eq!(c.cest.as_deref(), Some("0302100"));
    }

    #[test]
    fn destilado_com_st_sem_monofasico() {
        let f = FatosProduto {
            nome: "Cachaça 51".into(),
            vendido: true,
            compra: Some(ItemCompra { ncm: "22084000".into(), ..compra("5405", "500", "01") }),
            ..Default::default()
        };
        assert_eq!(classificar(&f).grupo_id, grupo_padrao::REVENDA_ST);
    }

    #[test]
    fn prato_com_ficha_tecnica() {
        let f = FatosProduto { nome: "Porção de fritas".into(), tem_composicao: true, vendido: true, estacao: "KITCHEN".into(), ..Default::default() };
        let c = classificar(&f);
        assert_eq!((c.tipo_item, c.grupo_id, c.confianca), (TipoItem::Producao, grupo_padrao::PRODUCAO, Confianca::Alta));
    }

    #[test]
    fn ingrediente_nao_vendido_e_insumo() {
        let f = FatosProduto { nome: "Batata congelada".into(), usado_como_insumo: true, ..Default::default() };
        assert_eq!(classificar(&f).grupo_id, grupo_padrao::INSUMO);
    }

    #[test]
    fn descartavel_e_uso_e_consumo() {
        let f = FatosProduto { nome: "Copo Descartável 300ml".into(), ..Default::default() };
        assert_eq!(classificar(&f).grupo_id, grupo_padrao::USO_CONSUMO);
    }

    #[test]
    fn bebida_sem_nota_tem_confianca_baixa() {
        let f = FatosProduto { nome: "Coca-Cola lata".into(), ncm: "22021000".into(), vendido: true, ..Default::default() };
        let c = classificar(&f);
        assert_eq!(c.grupo_id, grupo_padrao::BEBIDAS_FRIAS_ST);
        assert_eq!(c.confianca, Confianca::Baixa);
    }

    #[test]
    fn grupos_padrao_nascem_sem_validacao_e_com_ids_unicos() {
        let g = grupos_padrao();
        assert!(g.iter().all(|g| !g.validado));
        let mut ids: Vec<_> = g.iter().map(|g| g.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), g.len());
        // todo grupo vendável tem os códigos completos para o Simples
        for g in g.iter().filter(|g| g.tipo_item.vendavel()) {
            assert!(!g.cfop.is_empty() && !g.csosn.is_empty() && !g.pis_cst.is_empty(), "{}", g.id);
        }
    }
}
