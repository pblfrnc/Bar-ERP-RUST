//! Base de conhecimento da Reforma Tributária do consumo (IBS, CBS e IS) para o BarERP: o que a API da Focus NFe
//! pede nos campos novos e a tabela oficial de classificação tributária.
//!
//! É a parte de recuperação de um RAG: [`Base::buscar`] devolve os trechos mais relevantes para uma pergunta e
//! [`Base::contexto`] já os formata, com a fonte, para entrar no prompt de um modelo ou aparecer numa tela de ajuda.
//! Tudo vem embutido no binário (textos em `base/*.md`, tabelas em `dados/*.json`) e a busca é por palavras (BM25),
//! sem rede e sem modelo de embeddings: o vocabulário é técnico e exato (`cbs_aliquota`, `cClassTrib`, `200047`),
//! que é onde a busca por palavras acerta mais.
//!
//! Além da busca há consultas exatas para o código usar direto: [`Base::classificacao`] e [`Base::campo`].
//!
//! Para atualizar o conteúdo, ver `base/08-fontes-e-lacunas.md`.

mod texto;

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

pub use texto::termos;

/// Textos explicativos, um arquivo por assunto. Cada seção `## ` vira um trecho.
const DOCUMENTOS: &[&str] = &[
    include_str!("../base/01-visao-geral.md"),
    include_str!("../base/02-simples-nacional.md"),
    include_str!("../base/03-campos-na-api.md"),
    include_str!("../base/04-bares-e-restaurantes.md"),
    include_str!("../base/05-credito-debito-devolucao.md"),
    include_str!("../base/06-eventos.md"),
    include_str!("../base/07-outros-documentos.md"),
    include_str!("../base/08-fontes-e-lacunas.md"),
    include_str!("../base/09-regras-nt-2025-002.md"),
];
const CLASSTRIB_JSON: &str = include_str!("../dados/classtrib.json");
const CAMPOS_JSON: &str = include_str!("../dados/campos_focus.json");

const URL_CLASSTRIB: &str = "https://dfe-portal.svrs.rs.gov.br/DFE/TabelaClassificacaoTributaria";
const URL_CAMPOS_NOTA: &str = "https://campos.focusnfe.com.br/nfe/NotaFiscalXML.html";
const URL_CAMPOS_ITEM: &str = "https://campos.focusnfe.com.br/nfe/ItemNotaFiscalXML.html";

// Parâmetros usuais do BM25
const K1: f64 = 1.4;
const B: f64 = 0.75;
/// Quantas vezes o título do trecho entra na contagem de termos (título pesa mais que corpo).
const PESO_TITULO: usize = 3;

/// Peso de um termo da base que só bate com a pergunta pelo começo da palavra ("devolver" × "devolução").
const PESO_APROXIMADO: f64 = 0.5;
/// Letras iniciais que precisam coincidir na busca aproximada.
const PREFIXO_APROXIMADO: usize = 5;

/// Trecho mais o que dele entra no índice.
struct Indexavel {
    trecho: Trecho,
    /// Título próprio do trecho (a seção, o código, o campo): pesa [`PESO_TITULO`]
    forte: String,
    /// Texto indexado. Nas tabelas é só o que distingue a linha: os rótulos repetidos em todas as linhas
    /// ("Simples Nacional:", "Aceito em NFC-e:") ficam de fora, senão essas palavras param de discriminar.
    corpo: String,
}

/// De onde veio o trecho.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origem {
    /// Seção de um texto de `base/*.md`
    Texto,
    /// Uma linha da tabela oficial de cClassTrib
    Classificacao,
    /// Um campo da API da Focus NFe
    Campo,
}

/// Unidade de conhecimento devolvida pela busca.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trecho {
    /// Identificador estável: `01-visao-geral#2`, `cclasstrib:200047`, `campo:item:cbs_aliquota`
    pub id: String,
    pub origem: Origem,
    pub titulo: String,
    pub texto: String,
    /// Nome da fonte, para citar junto da resposta
    pub fonte: String,
    pub url: String,
    /// Data em que a fonte foi lida (AAAA-MM-DD)
    pub lido_em: String,
}

/// Linha da tabela oficial de classificação tributária do IBS/CBS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Classificacao {
    /// cClassTrib, 6 dígitos
    pub codigo: String,
    /// CST do IBS/CBS, 3 dígitos (os três primeiros do código)
    pub cst: String,
    pub nome_cst: String,
    pub descricao: String,
    /// Percentual de redução da alíquota do IBS (0 a 100)
    pub reducao_ibs: f64,
    /// Percentual de redução da alíquota da CBS (0 a 100)
    pub reducao_cbs: f64,
    pub tipo_aliquota: String,
    /// Tratamento na receita bruta do Simples Nacional
    pub receita_simples: String,
    /// Regra do indicador de doação (`ibs_cbs_indicacao_doacao`)
    pub doacao: String,
    /// O CST exige o grupo de tributação (alíquotas e valores) no item
    pub exige_tributacao: bool,
    /// O CST exige o grupo de redução de alíquota (percentual de redução e alíquota efetiva)
    pub reducao_aliquota: bool,
    pub monofasica: bool,
    pub diferimento: bool,
    pub tributacao_regular: bool,
    pub permite_credito_presumido: bool,
    pub estorno_credito: bool,
    /// Aceito em NF-e (modelo 55)
    pub nfe: bool,
    /// Aceito em NFC-e (modelo 65)
    pub nfce: bool,
    /// Anexo da LC 214/2025 que lista os NCM alcançados, quando houver
    pub anexo: Option<i64>,
    /// Link do artigo da lei
    pub lei: String,
    pub inicio_vigencia: String,
    /// Vazio = sem fim de vigência
    pub fim_vigencia: String,
    pub publicacao: String,
}

impl Classificacao {
    /// Vigente na data (AAAA-MM-DD).
    pub fn vigente_em(&self, data: &str) -> bool {
        self.inicio_vigencia.as_str() <= data && (self.fim_vigencia.is_empty() || data <= self.fim_vigencia.as_str())
    }
}

/// Onde o campo entra no JSON enviado à Focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Nivel {
    /// Cabeçalho da nota
    Nota,
    /// Dentro de `items[]`
    Item,
    /// Totais, também no cabeçalho
    Total,
}

impl Nivel {
    pub fn nome(self) -> &'static str {
        match self {
            Nivel::Nota => "cabeçalho da nota",
            Nivel::Item => "item",
            Nivel::Total => "totais da nota",
        }
    }
}

/// Campo da reforma na API de NF-e/NFC-e da Focus NFe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Campo {
    /// Nome no JSON
    pub nome: String,
    pub nivel: Nivel,
    /// Grupo de tributos a que pertence ("IBS da UF", "Monofasia de IBS/CBS"...)
    pub grupo: String,
    /// Tag correspondente no XML da nota; vazio nos campos que só agrupam outros
    pub tag: String,
    /// Tipo e tamanho como a Focus documenta ("Decimal[13.2]"); vazio quando a Focus não informa
    pub tipo: String,
    pub obrigatorio: bool,
    pub descricao: String,
}

/// Resultado da busca, do mais para o menos relevante.
#[derive(Debug, Clone, Copy)]
pub struct Achado<'a> {
    pub trecho: &'a Trecho,
    /// Pontuação BM25; só serve para comparar achados da mesma busca
    pub pontos: f64,
}

/// A base carregada e indexada.
pub struct Base {
    trechos: Vec<Trecho>,
    classificacoes: Vec<Classificacao>,
    campos: Vec<Campo>,
    /// termo → (índice do trecho, ocorrências)
    indice: HashMap<String, Vec<(u32, u32)>>,
    tamanhos: Vec<u32>,
    tamanho_medio: f64,
}

static EMBUTIDA: LazyLock<Base> = LazyLock::new(|| {
    Base::montar(DOCUMENTOS, CLASSTRIB_JSON, CAMPOS_JSON).expect("base de conhecimento embutida inválida")
});

impl Base {
    /// A base que vem no binário. Monta o índice na primeira chamada.
    pub fn embutida() -> &'static Base {
        &EMBUTIDA
    }

    /// Monta a base a partir dos textos e das tabelas. Só falha se um JSON estiver malformado.
    pub fn montar(documentos: &[&str], classtrib_json: &str, campos_json: &str) -> Result<Base, serde_json::Error> {
        let classificacoes: Vec<Classificacao> = serde_json::from_str(classtrib_json)?;
        let campos: Vec<Campo> = serde_json::from_str(campos_json)?;

        let mut itens: Vec<Indexavel> = documentos.iter().flat_map(|d| trechos_do_documento(d)).collect();
        let lido_em = itens.first().map(|i| i.trecho.lido_em.clone()).unwrap_or_default();
        itens.extend(classificacoes.iter().map(|c| Indexavel {
            trecho: trecho_da_classificacao(c, &lido_em),
            forte: format!("cClassTrib {} classificação tributária CST {} {}", c.codigo, c.cst, c.nome_cst),
            corpo: c.descricao.clone(),
        }));
        itens.extend(campos.iter().map(|c| Indexavel {
            trecho: trecho_do_campo(c, &lido_em),
            forte: format!("campo {} {}", c.nome, c.tag),
            corpo: format!("{} {}", c.grupo, c.descricao),
        }));

        let mut indice: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
        let mut tamanhos = Vec::with_capacity(itens.len());
        let mut trechos = Vec::with_capacity(itens.len());
        for (i, item) in itens.into_iter().enumerate() {
            let mut contagem: HashMap<String, u32> = HashMap::new();
            for termo in termos(&item.forte) {
                *contagem.entry(termo).or_default() += PESO_TITULO as u32;
            }
            for termo in termos(&item.corpo) {
                *contagem.entry(termo).or_default() += 1;
            }
            tamanhos.push(contagem.values().sum());
            for (termo, n) in contagem {
                indice.entry(termo).or_default().push((i as u32, n));
            }
            trechos.push(item.trecho);
        }
        let tamanho_medio = tamanhos.iter().map(|&t| t as f64).sum::<f64>() / tamanhos.len().max(1) as f64;
        Ok(Base { trechos, classificacoes, campos, indice, tamanhos, tamanho_medio })
    }

    /// Todos os trechos, na ordem de carga.
    pub fn trechos(&self) -> &[Trecho] {
        &self.trechos
    }

    /// Os `limite` trechos mais relevantes para a pergunta. Vazio quando nenhum termo da pergunta existe na base.
    pub fn buscar(&self, pergunta: &str, limite: usize) -> Vec<Achado<'_>> {
        self.buscar_em(pergunta, limite, |_| true)
    }

    /// Como [`Base::buscar`], restrita a uma origem (só textos, só classificações ou só campos).
    pub fn buscar_por_origem(&self, pergunta: &str, origem: Origem, limite: usize) -> Vec<Achado<'_>> {
        self.buscar_em(pergunta, limite, |t| t.origem == origem)
    }

    fn buscar_em(&self, pergunta: &str, limite: usize, aceita: impl Fn(&Trecho) -> bool) -> Vec<Achado<'_>> {
        let mut consulta = termos(pergunta);
        consulta.sort();
        consulta.dedup();
        let total = self.trechos.len() as f64;
        let mut pontos: HashMap<u32, f64> = HashMap::new();
        let mut pontuar = |ocorrencias: &[(u32, u32)], peso: f64| {
            let n = ocorrencias.len() as f64;
            let idf = ((total - n + 0.5) / (n + 0.5) + 1.0).ln();
            for &(i, freq) in ocorrencias {
                let freq = freq as f64;
                let norma = 1.0 - B + B * self.tamanhos[i as usize] as f64 / self.tamanho_medio;
                *pontos.entry(i).or_default() += peso * idf * freq * (K1 + 1.0) / (freq + K1 * norma);
            }
        };
        for termo in &consulta {
            if let Some(ocorrencias) = self.indice.get(termo) {
                pontuar(ocorrencias, 1.0);
            } else if let Some(prefixo) = prefixo_aproximado(termo) {
                // Palavra que a base não tem: vale, com peso menor, quem começa igual
                let mut parecidos: Vec<&String> = self.indice.keys().filter(|t| t.starts_with(prefixo)).collect();
                parecidos.sort();
                for parecido in parecidos {
                    pontuar(&self.indice[parecido], PESO_APROXIMADO);
                }
            }
        }
        let mut achados: Vec<Achado<'_>> = pontos
            .into_iter()
            .map(|(i, pontos)| Achado { trecho: &self.trechos[i as usize], pontos })
            .filter(|a| aceita(a.trecho))
            .collect();
        // Empate decidido pelo id, para a ordem não depender do HashMap
        achados.sort_by(|a, b| b.pontos.total_cmp(&a.pontos).then_with(|| a.trecho.id.cmp(&b.trecho.id)));
        achados.truncate(limite);
        achados
    }

    /// Os trechos mais relevantes já formatados para entrar num prompt: numerados, com título e fonte.
    /// Devolve `None` quando a base não tem nada sobre a pergunta (melhor dizer "não sei" do que inventar).
    pub fn contexto(&self, pergunta: &str, limite: usize) -> Option<String> {
        let achados = self.buscar(pergunta, limite);
        if achados.is_empty() {
            return None;
        }
        let mut saida = String::new();
        for (i, a) in achados.iter().enumerate() {
            let t = a.trecho;
            saida.push_str(&format!(
                "[{}] {}\n{}\nFonte: {} ({}), lida em {}\n\n",
                i + 1,
                t.titulo,
                t.texto,
                t.fonte,
                t.url,
                t.lido_em
            ));
        }
        Some(saida.trim_end().to_string())
    }

    /// A tabela oficial inteira.
    pub fn classificacoes(&self) -> &[Classificacao] {
        &self.classificacoes
    }

    /// Classificação pelo cClassTrib (6 dígitos).
    pub fn classificacao(&self, codigo: &str) -> Option<&Classificacao> {
        let codigo = codigo.trim();
        self.classificacoes.iter().find(|c| c.codigo == codigo)
    }

    /// Classificações aceitas em NFC-e e vigentes na data (AAAA-MM-DD).
    pub fn classificacoes_nfce(&self, data: &str) -> Vec<&Classificacao> {
        self.classificacoes.iter().filter(|c| c.nfce && c.vigente_em(data)).collect()
    }

    /// Todos os campos da reforma na API da Focus.
    pub fn campos(&self) -> &[Campo] {
        &self.campos
    }

    /// Campo pelo nome no JSON e pelo nível (há nomes repetidos entre item e totais).
    pub fn campo(&self, nome: &str, nivel: Nivel) -> Option<&Campo> {
        self.campos.iter().find(|c| c.nivel == nivel && c.nome == nome)
    }
}

/// Começo da palavra usado na busca aproximada. Só palavras de letras e mais longas que o prefixo: código e
/// número têm de bater exatamente.
fn prefixo_aproximado(termo: &str) -> Option<&str> {
    let so_letras = termo.chars().all(|c| c.is_ascii_lowercase());
    (so_letras && termo.len() > PREFIXO_APROXIMADO).then(|| &termo[..PREFIXO_APROXIMADO])
}

/// Divide um documento em trechos, um por seção `## `. O cabeçalho entre `---` dá título, fonte, url e data.
fn trechos_do_documento(documento: &str) -> Vec<Indexavel> {
    let (meta, corpo) = separar_cabecalho(documento);
    let valor = |chave: &str| meta.get(chave).cloned().unwrap_or_default();
    let titulo_doc = valor("titulo");
    let slug = valor("id");

    let mut trechos = Vec::new();
    let mut titulo = String::new();
    let mut linhas: Vec<&str> = Vec::new();
    let mut fechar = |titulo: &str, linhas: &mut Vec<&str>| {
        let texto = linhas.join("\n").trim().to_string();
        linhas.clear();
        if texto.is_empty() {
            return;
        }
        let n = trechos.len() + 1;
        trechos.push(Indexavel {
            trecho: Trecho {
                id: format!("{slug}#{n}"),
                origem: Origem::Texto,
                titulo: if titulo.is_empty() { titulo_doc.clone() } else { format!("{titulo_doc}: {titulo}") },
                texto: texto.clone(),
                fonte: valor("fonte"),
                url: valor("url"),
                lido_em: valor("lido_em"),
            },
            forte: titulo.to_string(),
            corpo: texto,
        });
    };
    for linha in corpo.lines() {
        if let Some(novo) = linha.strip_prefix("## ") {
            fechar(&titulo, &mut linhas);
            titulo = novo.trim().to_string();
        } else {
            linhas.push(linha);
        }
    }
    fechar(&titulo, &mut linhas);
    trechos
}

/// Separa o cabeçalho `--- chave: valor ---` do resto. O `id` do documento é derivado do título quando falta.
fn separar_cabecalho(documento: &str) -> (HashMap<String, String>, &str) {
    let mut meta = HashMap::new();
    let Some(resto) = documento.strip_prefix("---\n") else { return (meta, documento) };
    let Some(fim) = resto.find("\n---\n") else { return (meta, documento) };
    for linha in resto[..fim].lines() {
        if let Some((chave, valor)) = linha.split_once(':') {
            meta.insert(chave.trim().to_string(), valor.trim().to_string());
        }
    }
    if !meta.contains_key("id") {
        let slug = termos(meta.get("titulo").map(String::as_str).unwrap_or("documento")).join("-");
        meta.insert("id".into(), slug);
    }
    (meta, &resto[fim + 5..])
}

fn sim_nao(valor: bool) -> &'static str {
    if valor {
        "sim"
    } else {
        "não"
    }
}

fn trecho_da_classificacao(c: &Classificacao, lido_em: &str) -> Trecho {
    let mut texto = format!(
        "cClassTrib {} (CST {} {}): {}\nRedução de alíquota: IBS {}%, CBS {}%. Tipo de alíquota: {}.\n\
         Aceito em NFC-e: {}. Aceito em NF-e: {}. Exige grupo de tributação no item: {}.\n\
         Simples Nacional: {}. Doação: {}.",
        c.codigo,
        c.cst,
        c.nome_cst,
        c.descricao,
        c.reducao_ibs,
        c.reducao_cbs,
        c.tipo_aliquota,
        sim_nao(c.nfce),
        sim_nao(c.nfe),
        sim_nao(c.exige_tributacao),
        c.receita_simples,
        c.doacao
    );
    if let Some(anexo) = c.anexo {
        texto.push_str(&format!(" Anexo da LC 214/2025: {anexo}."));
    }
    let fim = if c.fim_vigencia.is_empty() { "sem fim definido" } else { &c.fim_vigencia };
    texto.push_str(&format!("\nVigência: desde {}, {fim}.", c.inicio_vigencia));
    if !c.lei.is_empty() {
        texto.push_str(&format!(" Lei: {}", c.lei));
    }
    Trecho {
        id: format!("cclasstrib:{}", c.codigo),
        origem: Origem::Classificacao,
        titulo: format!("Classificação tributária {} (CST {} {})", c.codigo, c.cst, c.nome_cst),
        texto,
        fonte: "Tabela de CST e Classificação Tributária do IBS/CBS (SVRS)".into(),
        url: URL_CLASSTRIB.into(),
        lido_em: lido_em.into(),
    }
}

fn trecho_do_campo(c: &Campo, lido_em: &str) -> Trecho {
    let nivel = match c.nivel {
        Nivel::Nota => "nota",
        Nivel::Item => "item",
        Nivel::Total => "total",
    };
    let mut texto = format!("Campo `{}` da API da Focus NFe, enviado em: {}. Grupo: {}.", c.nome, c.nivel.nome(), c.grupo);
    if !c.tag.is_empty() {
        texto.push_str(&format!(" Tag XML: {}.", c.tag));
    }
    if !c.tipo.is_empty() {
        texto.push_str(&format!(" Tipo: {}.", c.tipo));
    }
    texto.push_str(if c.obrigatorio { " Obrigatório." } else { " Opcional." });
    texto.push_str(&format!("\n{}", c.descricao.replace(" | ", "\n- ")));
    Trecho {
        id: format!("campo:{nivel}:{}", c.nome),
        origem: Origem::Campo,
        titulo: format!("Campo {} ({})", c.nome, c.nivel.nome()),
        texto,
        fonte: "Documentação de campos da NF-e/NFC-e da Focus NFe".into(),
        url: if c.nivel == Nivel::Item { URL_CAMPOS_ITEM } else { URL_CAMPOS_NOTA }.into(),
        lido_em: lido_em.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(achados: &[Achado<'_>]) -> Vec<String> {
        achados.iter().map(|a| a.trecho.id.clone()).collect()
    }

    #[test]
    fn base_embutida_carrega_tudo() {
        let base = Base::embutida();
        assert_eq!(base.classificacoes().len(), 173);
        assert_eq!(base.campos().len(), 137);
        let textos = base.trechos().iter().filter(|t| t.origem == Origem::Texto).count();
        assert!(textos >= 45, "esperava as seções dos 9 documentos, vieram {textos}");
        assert_eq!(base.trechos().len(), textos + 173 + 137);
        // Ids únicos e metadados preenchidos
        let mut vistos = std::collections::HashSet::new();
        for t in base.trechos() {
            assert!(vistos.insert(&t.id), "id repetido: {}", t.id);
            assert!(!t.titulo.is_empty() && !t.texto.is_empty() && !t.fonte.is_empty(), "trecho incompleto: {}", t.id);
            assert!(t.url.starts_with("https://"), "url de {}: {}", t.id, t.url);
            assert_eq!(t.lido_em, "2026-11-12");
        }
    }

    #[test]
    fn classificacao_de_bares_e_restaurantes() {
        let c = Base::embutida().classificacao("200047").unwrap();
        assert_eq!(c.cst, "200");
        assert_eq!((c.reducao_ibs, c.reducao_cbs), (40.0, 40.0));
        assert!(c.nfce && c.nfe && c.exige_tributacao);
        assert!(c.descricao.starts_with("Bares e Restaurantes"));
        assert!(c.vigente_em("2026-11-12"));
        assert!(!c.vigente_em("2025-01-01"));
        assert!(Base::embutida().classificacao("999999").is_none());
    }

    #[test]
    fn so_parte_das_classificacoes_vale_para_nfce() {
        let base = Base::embutida();
        let nfce = base.classificacoes_nfce("2026-11-12");
        assert_eq!(nfce.len(), 40);
        assert!(nfce.iter().any(|c| c.codigo == "410019"), "gorjeta");
        // Os três primeiros dígitos do cClassTrib são o CST
        assert!(base.classificacoes().iter().all(|c| c.codigo.len() == 6 && c.codigo.starts_with(&c.cst)));
    }

    #[test]
    fn campo_com_nome_repetido_depende_do_nivel() {
        let base = Base::embutida();
        let item = base.campo("ibs_cbs_base_calculo", Nivel::Item).unwrap();
        let total = base.campo("ibs_cbs_base_calculo", Nivel::Total).unwrap();
        assert_eq!((item.tag.as_str(), total.tag.as_str()), ("vBC", "vBCIBSCBS"));
        let cst = base.campo("ibs_cbs_situacao_tributaria", Nivel::Item).unwrap();
        assert!(cst.obrigatorio);
        assert_eq!(cst.tipo, "String[3]");
        assert!(base.campo("ibs_cbs_situacao_tributaria", Nivel::Nota).is_none());
    }

    #[test]
    fn busca_acha_o_assunto_certo() {
        let base = Base::embutida();
        let casos: &[(&str, &str)] = &[
            // A seção "Código específico de bares e restaurantes: 200047" explica mais que a linha da tabela
            ("qual a classificação tributária de bar e restaurante?", "04-bares-e-restaurantes#3"),
            ("cClassTrib 200047", "cclasstrib:200047"),
            ("a gorjeta entra na base de cálculo do IBS?", "04-bares-e-restaurantes#4"),
            ("cclasstrib da gorjeta", "cclasstrib:410019"),
            ("meu bar é do simples, preciso mandar CBS na NFC-e?", "02-simples-nacional#1"),
            ("cbs_aliquota", "campo:item:cbs_aliquota"),
            ("qual a tag xml de ibs_uf_valor", "campo:item:ibs_uf_valor"),
            ("200003", "cclasstrib:200003"),
        ];
        for (pergunta, esperado) in casos {
            let achados = ids(&base.buscar(pergunta, 5));
            assert!(achados.iter().any(|id| id == esperado), "{pergunta:?} devolveu {achados:?}");
        }
    }

    #[test]
    fn busca_em_textos_acha_as_secoes() {
        let base = Base::embutida();
        let casos: &[(&str, &str)] = &[
            ("empresa do simples nacional precisa enviar IBS e CBS em 2026?", "Simples Nacional em 2026: precisa mandar"),
            ("quais são as alíquotas de teste?", "Alíquotas de teste de 2026"),
            ("como emitir nota de débito por perda de estoque", "Tipos de nota de débito"),
            ("evento de imobilização de item", "Eventos do destinatário"),
            ("o SAT acabou?", "SAT e MF-e descontinuados"),
            ("quando termina a transição da reforma", "Cronograma da transição"),
        ];
        for (pergunta, esperado) in casos {
            let achados = base.buscar_por_origem(pergunta, Origem::Texto, 3);
            assert!(
                achados.iter().any(|a| a.trecho.titulo.contains(esperado)),
                "{pergunta:?} devolveu {:?}",
                achados.iter().map(|a| &a.trecho.titulo).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn palavra_que_a_base_nao_tem_bate_pelo_comeco() {
        let base = Base::embutida();
        assert!(!base.indice.contains_key("devolver"), "o teste perde o sentido se a palavra entrar na base");
        let achados = base.buscar_por_origem("como devolver mercadoria", Origem::Texto, 3);
        assert!(achados.iter().any(|a| a.trecho.titulo.contains("Devolução passa a referenciar o item")));
        // Código não tem busca aproximada
        assert!(base.buscar("200099", 3).is_empty());
    }

    #[test]
    fn busca_ignora_acento_caixa_e_plural() {
        let base = Base::embutida();
        let a = ids(&base.buscar("ALIQUOTAS REDUCAO bares", 5));
        let b = ids(&base.buscar("alíquota redução bar", 5));
        assert_eq!(a, b);
    }

    #[test]
    fn pergunta_fora_do_assunto_nao_devolve_nada() {
        let base = Base::embutida();
        assert!(base.buscar("xyzzy plugh", 5).is_empty());
        assert!(base.buscar("", 5).is_empty());
        assert!(base.contexto("xyzzy plugh", 5).is_none());
    }

    #[test]
    fn contexto_traz_fonte_e_respeita_o_limite() {
        let contexto = Base::embutida().contexto("gorjeta no restaurante", 2).unwrap();
        assert!(contexto.starts_with("[1] "));
        assert!(contexto.contains("\n[2] ") && !contexto.contains("\n[3] "));
        assert_eq!(contexto.matches("Fonte: ").count(), 2);
        assert!(contexto.contains("lida em 2026-11-12"));
    }

    #[test]
    fn ordem_da_busca_e_estavel() {
        let base = Base::embutida();
        let primeira = ids(&base.buscar("valor do diferimento", 10));
        for _ in 0..5 {
            assert_eq!(ids(&base.buscar("valor do diferimento", 10)), primeira);
        }
    }

    #[test]
    fn documento_sem_cabecalho_ou_sem_secoes() {
        let base = Base::montar(&["texto solto sobre gorjeta"], "[]", "[]").unwrap();
        assert_eq!(base.trechos().len(), 1);
        assert_eq!(base.buscar("gorjeta", 3).len(), 1);
        assert!(Base::montar(&[], "[]", "[]").unwrap().buscar("gorjeta", 3).is_empty());
        assert!(Base::montar(&[], "{", "[]").is_err());
    }
}
