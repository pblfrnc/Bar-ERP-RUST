//! Grupos tributários e dados fiscais dos produtos (as regras ficam em `barerp_core::tributacao`).
//!
//! Colunas só do app nativo: `Product.itemType`, `fiscalGroupId`, `origem`, `fiscalSource` e
//! `fiscalReviewedAt`, e a tabela `FiscalGroup`. O XML das notas de compra é devolvido cru
//! ([`notas_de_compra`]): quem lê o XML é o `barerp-fiscal`, que este crate não conhece.

use std::collections::{HashMap, HashSet};

use barerp_core::ids;
use barerp_core::tributacao::{self as trib, CadastroFiscal, FatosProduto, GrupoFiscal, ItemCompra, TipoItem};
use serde::Serialize;
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::{Db, DbError, DbResult, DbTime};

// ============================================================
// Grupos tributários
// ============================================================

#[derive(FromRow)]
struct GrupoRow {
    id: String,
    name: String,
    description: Option<String>,
    #[sqlx(rename = "itemType")]
    item_type: Option<String>,
    cfop: Option<String>,
    csosn: Option<String>,
    #[sqlx(rename = "cstIcms")]
    cst_icms: Option<String>,
    #[sqlx(rename = "aliquotaIcms")]
    aliquota_icms: Option<f64>,
    #[sqlx(rename = "pisCst")]
    pis_cst: Option<String>,
    #[sqlx(rename = "cofinsCst")]
    cofins_cst: Option<String>,
    #[sqlx(rename = "icmsSt")]
    icms_st: bool,
    monofasico: bool,
    #[sqlx(rename = "requireCest")]
    require_cest: bool,
    validated: bool,
    #[sqlx(rename = "cClassTrib")]
    cclasstrib: Option<String>,
}

impl From<GrupoRow> for GrupoFiscal {
    fn from(r: GrupoRow) -> Self {
        let s = |v: Option<String>| v.unwrap_or_default();
        GrupoFiscal {
            id: r.id,
            nome: r.name,
            descricao: s(r.description),
            tipo_item: r.item_type.as_deref().and_then(TipoItem::do_codigo).unwrap_or_default(),
            cfop: s(r.cfop),
            csosn: s(r.csosn),
            cst_icms: s(r.cst_icms),
            aliquota_icms: r.aliquota_icms,
            pis_cst: s(r.pis_cst),
            cofins_cst: s(r.cofins_cst),
            substituicao: r.icms_st,
            monofasico: r.monofasico,
            exige_cest: r.require_cest,
            validado: r.validated,
            cclasstrib: s(r.cclasstrib),
        }
    }
}

const COLUNAS_GRUPO: &str = r#""id", "name", "description", "itemType", "cfop", "csosn", "cstIcms", CAST("aliquotaIcms" AS REAL) AS "aliquotaIcms",
    "pisCst", "cofinsCst", "icmsSt", "monofasico", "requireCest", "validated", "cClassTrib""#;

async fn inserir_grupo(conn: &mut SqliteConnection, g: &GrupoFiscal, ordem: i64) -> sqlx::Result<()> {
    let agora = DbTime::now();
    sqlx::query(
        r#"INSERT INTO "FiscalGroup" ("id", "name", "description", "itemType", "cfop", "csosn", "cstIcms", "aliquotaIcms",
             "pisCst", "cofinsCst", "icmsSt", "monofasico", "requireCest", "validated", "cClassTrib", "sortOrder", "createdAt", "updatedAt")
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
    )
    .bind(&g.id)
    .bind(g.nome.trim())
    .bind(g.descricao.trim())
    .bind(g.tipo_item.codigo())
    .bind(g.cfop.trim())
    .bind(g.csosn.trim())
    .bind(g.cst_icms.trim())
    .bind(g.aliquota_icms)
    .bind(g.pis_cst.trim())
    .bind(g.cofins_cst.trim())
    .bind(g.substituicao)
    .bind(g.monofasico)
    .bind(g.exige_cest)
    .bind(g.validado)
    .bind(g.cclasstrib.trim())
    .bind(ordem)
    .bind(agora)
    .bind(agora)
    .execute(conn)
    .await?;
    Ok(())
}

/// Cria os grupos padrão na primeira abertura (tabela vazia). Chamado pelas migrações.
pub async fn criar_grupos_padrao(pool: &SqlitePool) -> sqlx::Result<()> {
    let total: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "FiscalGroup""#).fetch_one(pool).await?;
    if total > 0 {
        return Ok(());
    }
    let mut conn = pool.acquire().await?;
    for (i, g) in trib::grupos_padrao().iter().enumerate() {
        inserir_grupo(&mut conn, g, i as i64).await?;
    }
    tracing::info!("[migrações] grupos tributários padrão criados (a conferir pelo contador)");
    Ok(())
}

/// Grupos na ordem de cadastro.
pub async fn listar_grupos(db: &Db) -> DbResult<Vec<GrupoFiscal>> {
    let rows: Vec<GrupoRow> = sqlx::query_as(&format!(
        r#"SELECT {COLUNAS_GRUPO} FROM "FiscalGroup" ORDER BY "sortOrder", "name" COLLATE NOCASE"#
    ))
    .fetch_all(db.pool())
    .await?;
    Ok(rows.into_iter().map(GrupoFiscal::from).collect())
}

/// Quantos produtos ativos usam cada grupo.
pub async fn produtos_por_grupo(db: &Db) -> DbResult<HashMap<String, i64>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        r#"SELECT "fiscalGroupId", COUNT(*) FROM "Product" WHERE "fiscalGroupId" IS NOT NULL AND "isActive" = 1 GROUP BY "fiscalGroupId""#,
    )
    .fetch_all(db.pool())
    .await?;
    Ok(rows.into_iter().collect())
}

/// Cria (id vazio) ou altera um grupo. Devolve o id.
pub async fn salvar_grupo(db: &Db, g: &GrupoFiscal) -> DbResult<String> {
    if g.nome.trim().is_empty() {
        return Err(DbError::rule("Informe o nome do grupo tributário."));
    }
    let cfop: String = g.cfop.chars().filter(char::is_ascii_digit).collect();
    if g.tipo_item.vendavel() && cfop.len() != 4 {
        return Err(DbError::rule("Informe o CFOP de venda do grupo (4 dígitos, ex.: 5102)."));
    }
    if g.tipo_item.vendavel() && !cfop.starts_with('5') {
        return Err(DbError::rule("O CFOP de venda do grupo é de venda dentro do estado (começa com 5)."));
    }
    let cclasstrib: String = g.cclasstrib.chars().filter(char::is_ascii_digit).collect();
    if !cclasstrib.is_empty() && cclasstrib.len() != 6 {
        return Err(DbError::rule("A classificação tributária do IBS/CBS (cClassTrib) tem 6 dígitos, ex.: 000001."));
    }
    let mut tx = db.begin_write().await?;
    let id = if g.id.trim().is_empty() {
        let ordem: i64 = sqlx::query_scalar(r#"SELECT COALESCE(MAX("sortOrder"), -1) + 1 FROM "FiscalGroup""#)
            .fetch_one(&mut **tx)
            .await?;
        let novo = GrupoFiscal { id: ids::cuid(), cfop, cclasstrib, ..g.clone() };
        inserir_grupo(&mut tx, &novo, ordem).await?;
        novo.id
    } else {
        let n = sqlx::query(
            r#"UPDATE "FiscalGroup" SET "name" = ?, "description" = ?, "itemType" = ?, "cfop" = ?, "csosn" = ?, "cstIcms" = ?,
                 "aliquotaIcms" = ?, "pisCst" = ?, "cofinsCst" = ?, "icmsSt" = ?, "monofasico" = ?, "requireCest" = ?,
                 "validated" = ?, "cClassTrib" = ?, "updatedAt" = ?
               WHERE "id" = ?"#,
        )
        .bind(g.nome.trim())
        .bind(g.descricao.trim())
        .bind(g.tipo_item.codigo())
        .bind(&cfop)
        .bind(g.csosn.trim())
        .bind(g.cst_icms.trim())
        .bind(g.aliquota_icms)
        .bind(g.pis_cst.trim())
        .bind(g.cofins_cst.trim())
        .bind(g.substituicao)
        .bind(g.monofasico)
        .bind(g.exige_cest)
        .bind(g.validado)
        .bind(&cclasstrib)
        .bind(DbTime::now())
        .bind(&g.id)
        .execute(&mut **tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(DbError::not_found("Grupo tributário não encontrado."));
        }
        g.id.clone()
    };
    tx.commit().await?;
    Ok(id)
}

/// Exclui um grupo que nenhum produto usa.
pub async fn excluir_grupo(db: &Db, id: &str) -> DbResult<()> {
    let mut tx = db.begin_write().await?;
    let em_uso: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Product" WHERE "fiscalGroupId" = ?"#)
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;
    if em_uso > 0 {
        return Err(DbError::rule(format!(
            "{em_uso} produto(s) usam este grupo. Mude o grupo deles no Saneamento fiscal antes de excluir."
        )));
    }
    sqlx::query(r#"DELETE FROM "FiscalGroup" WHERE "id" = ?"#).bind(id).execute(&mut **tx).await?;
    tx.commit().await?;
    Ok(())
}

// ============================================================
// Dados fiscais dos produtos
// ============================================================

#[derive(FromRow)]
struct CadastroRow {
    id: String,
    name: String,
    ncm: Option<String>,
    cest: Option<String>,
    cfop: Option<String>,
    origem: Option<String>,
    #[sqlx(rename = "itemType")]
    item_type: Option<String>,
    #[sqlx(rename = "fiscalGroupId")]
    fiscal_group_id: Option<String>,
}

impl CadastroRow {
    fn cadastro(&self) -> CadastroFiscal {
        let s = |v: &Option<String>| v.clone().unwrap_or_default();
        CadastroFiscal {
            nome: self.name.clone(),
            ncm: s(&self.ncm),
            cest: s(&self.cest),
            origem: s(&self.origem),
            tipo_item: self.item_type.as_deref().and_then(TipoItem::do_codigo),
            grupo_id: self.fiscal_group_id.clone().filter(|g| !g.is_empty()),
            cfop: s(&self.cfop),
        }
    }
}

/// Cadastro fiscal dos produtos pedidos (na emissão da nota), por id.
pub async fn cadastros(db: &Db, product_ids: &[String]) -> DbResult<HashMap<String, CadastroFiscal>> {
    let mut out = HashMap::new();
    for id in product_ids.iter().collect::<HashSet<_>>() {
        let row: Option<CadastroRow> = sqlx::query_as(
            r#"SELECT "id", "name", "ncm", "cest", "cfop", "origem", "itemType", "fiscalGroupId" FROM "Product" WHERE "id" = ?"#,
        )
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
        if let Some(r) = row {
            out.insert(r.id.clone(), r.cadastro());
        }
    }
    Ok(out)
}

/// Um produto para a tela de Saneamento fiscal.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProdutoSaneamento {
    pub id: String,
    pub codigo: String,
    pub ean: String,
    pub box_ean: String,
    pub categoria: String,
    pub preco: f64,
    pub estoque: f64,
    pub cadastro: CadastroFiscal,
    /// De onde vieram os dados fiscais ("NF-e 1234 (Distribuidora) — automático", "Saneamento", "Cadastro").
    pub fonte: String,
    /// Alguém conferiu e confirmou os dados fiscais.
    pub revisado: bool,
    /// Fatos para o classificador (sem a compra: quem lê o XML preenche `fatos.compra`).
    pub fatos: FatosProduto,
    /// Chave da última NF-e de compra que deu entrada no produto.
    pub chave_compra: Option<String>,
}

#[derive(FromRow)]
struct SaneamentoRow {
    #[sqlx(flatten)]
    cad: CadastroRow,
    code: Option<String>,
    ean: Option<String>,
    #[sqlx(rename = "boxEan")]
    box_ean: Option<String>,
    categoria: Option<String>,
    price: f64,
    stock: f64,
    #[sqlx(rename = "kdsStation")]
    kds_station: String,
    #[sqlx(rename = "fiscalSource")]
    fiscal_source: Option<String>,
    revisado: bool,
}

/// Produtos ativos com o cadastro fiscal e os fatos do classificador (ficha técnica, uso como insumo,
/// última nota de compra), em ordem alfabética.
pub async fn produtos_para_saneamento(db: &Db) -> DbResult<Vec<ProdutoSaneamento>> {
    let rows: Vec<SaneamentoRow> = sqlx::query_as(
        r#"SELECT p."id", p."name", p."ncm", p."cest", p."cfop", p."origem", p."itemType", p."fiscalGroupId",
                  p."code", p."ean", p."boxEan", c."name" AS "categoria", CAST(p."price" AS REAL) AS "price",
                  CAST(p."stock" AS REAL) AS "stock", p."kdsStation", p."fiscalSource",
                  (p."fiscalReviewedAt" IS NOT NULL) AS "revisado"
           FROM "Product" p LEFT JOIN "Category" c ON c."id" = p."categoryId"
           WHERE p."isActive" = 1
           ORDER BY p."name" COLLATE NOCASE"#,
    )
    .fetch_all(db.pool())
    .await?;
    let com_ficha: HashSet<String> =
        sqlx::query_scalar(r#"SELECT DISTINCT "parentProductId" FROM "ProductComponent""#).fetch_all(db.pool()).await?.into_iter().collect();
    let insumos: HashSet<String> =
        sqlx::query_scalar(r#"SELECT DISTINCT "componentId" FROM "ProductComponent""#).fetch_all(db.pool()).await?.into_iter().collect();
    // Última nota de compra de cada produto (histórico de preços gravado na entrada da nota)
    let compras: Vec<(String, String)> = sqlx::query_as(
        r#"SELECT h."productId", h."nfeChave" FROM "PriceHistory" h
           WHERE h."nfeChave" IS NOT NULL AND h."nfeChave" <> ''
             AND h."createdAt" = (SELECT MAX(h2."createdAt") FROM "PriceHistory" h2
                                  WHERE h2."productId" = h."productId" AND h2."nfeChave" IS NOT NULL AND h2."nfeChave" <> '')"#,
    )
    .fetch_all(db.pool())
    .await?;
    let compras: HashMap<String, String> = compras.into_iter().collect();

    Ok(rows
        .into_iter()
        .map(|r| {
            let cadastro = r.cad.cadastro();
            let s = |v: Option<String>| v.unwrap_or_default();
            let fatos = FatosProduto {
                nome: cadastro.nome.clone(),
                categoria: r.categoria.clone().unwrap_or_default(),
                ncm: cadastro.ncm.clone(),
                tem_composicao: com_ficha.contains(&r.cad.id),
                usado_como_insumo: insumos.contains(&r.cad.id),
                vendido: r.price > 0.0,
                estacao: r.kds_station.clone(),
                compra: None,
            };
            ProdutoSaneamento {
                chave_compra: compras.get(&r.cad.id).cloned(),
                id: r.cad.id,
                codigo: s(r.code),
                ean: s(r.ean),
                box_ean: s(r.box_ean),
                categoria: s(r.categoria),
                preco: r.price,
                estoque: r.stock,
                cadastro,
                fonte: s(r.fiscal_source),
                revisado: r.revisado,
                fatos,
            }
        })
        .collect())
}

/// Nota de compra guardada (para ler os itens com o `barerp-fiscal`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NotaCompra {
    pub chave: String,
    /// "NF-e 1234 de Distribuidora X"
    pub descricao: String,
    pub xml: String,
}

/// XML das notas de compra pedidas (as que não têm XML guardado ficam de fora).
pub async fn notas_de_compra(db: &Db, chaves: &[String]) -> DbResult<Vec<NotaCompra>> {
    let mut out = Vec::new();
    for chave in chaves.iter().collect::<HashSet<_>>() {
        let row: Option<(String, Option<String>, Option<String>, String)> = sqlx::query_as(
            r#"SELECT "chave", "numero", "emitente", "xmlContent" FROM "NotaRecebida"
               WHERE ("chave" = ?1 OR REPLACE("chave", ' ', '') = ?1) AND "xmlContent" IS NOT NULL AND "xmlContent" <> ''
               LIMIT 1"#,
        )
        .bind(chave)
        .fetch_optional(db.pool())
        .await?;
        if let Some((_, numero, emitente, xml)) = row {
            out.push(NotaCompra { chave: chave.clone(), descricao: descricao_nota(numero.as_deref(), emitente.as_deref()), xml });
        }
    }
    Ok(out)
}

/// "NF-e 1234 de Distribuidora X"
pub fn descricao_nota(numero: Option<&str>, emitente: Option<&str>) -> String {
    let numero = numero.map(str::trim).filter(|n| !n.is_empty());
    let emitente = emitente.map(str::trim).filter(|e| !e.is_empty());
    match (numero, emitente) {
        (Some(n), Some(e)) => format!("NF-e {n} de {e}"),
        (Some(n), None) => format!("NF-e {n}"),
        (None, Some(e)) => format!("NF-e de {e}"),
        (None, None) => "NF-e de compra".into(),
    }
}

/// Alteração fiscal de um produto. `None` não mexe no campo; `Some("")` apaga (só NCM, CEST e origem).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlteracaoFiscal {
    pub product_id: String,
    pub tipo_item: Option<TipoItem>,
    /// `Some("")` tira o produto do grupo (volta à regra antiga).
    pub grupo_id: Option<String>,
    pub origem: Option<String>,
    pub ncm: Option<String>,
    pub cest: Option<String>,
    /// De onde vieram os dados ("Saneamento: NF-e 1234 de …", "Cadastro do produto").
    pub fonte: String,
    /// Marca como conferido por alguém.
    pub revisado: bool,
}

fn opcional(v: &Option<String>, so_digitos: bool) -> Option<Option<String>> {
    v.as_ref().map(|s| {
        let t = if so_digitos { s.chars().filter(char::is_ascii_digit).collect() } else { s.trim().to_string() };
        (!t.is_empty()).then_some(t)
    })
}

async fn gravar_alteracao(conn: &mut SqliteConnection, a: &AlteracaoFiscal, agora: DbTime) -> DbResult<bool> {
    let ncm = opcional(&a.ncm, true);
    let cest = opcional(&a.cest, true);
    let origem = opcional(&a.origem, true);
    if let Some(Some(o)) = &origem {
        if !trib::origem_valida(o) {
            return Err(DbError::rule(format!("Origem \"{o}\" inválida (use de 0 a 8).")));
        }
    }
    if let Some(Some(n)) = &ncm {
        if !trib::ncm_valido(n) {
            return Err(DbError::rule(format!("NCM \"{n}\" inválido: precisa ter 8 dígitos.")));
        }
    }
    let grupo = opcional(&a.grupo_id, false);
    let n = sqlx::query(
        r#"UPDATE "Product" SET
             "itemType" = CASE WHEN ?1 THEN ?2 ELSE "itemType" END,
             "fiscalGroupId" = CASE WHEN ?3 THEN ?4 ELSE "fiscalGroupId" END,
             "origem" = CASE WHEN ?5 THEN ?6 ELSE "origem" END,
             "ncm" = CASE WHEN ?7 THEN ?8 ELSE "ncm" END,
             "cest" = CASE WHEN ?9 THEN ?10 ELSE "cest" END,
             "fiscalSource" = CASE WHEN ?11 <> '' THEN ?11 ELSE "fiscalSource" END,
             "fiscalReviewedAt" = CASE WHEN ?12 THEN ?13 ELSE "fiscalReviewedAt" END,
             "updatedAt" = ?13
           WHERE "id" = ?14"#,
    )
    .bind(a.tipo_item.is_some())
    .bind(a.tipo_item.map(TipoItem::codigo))
    .bind(grupo.is_some())
    .bind(grupo.flatten())
    .bind(origem.is_some())
    .bind(origem.flatten())
    .bind(ncm.is_some())
    .bind(ncm.flatten())
    .bind(cest.is_some())
    .bind(cest.flatten())
    .bind(a.fonte.trim())
    .bind(a.revisado)
    .bind(agora)
    .bind(&a.product_id)
    .execute(conn)
    .await?
    .rows_affected();
    Ok(n > 0)
}

/// Grava as alterações numa transação (todas ou nenhuma). Devolve quantos produtos mudaram.
pub async fn aplicar(db: &Db, alteracoes: &[AlteracaoFiscal]) -> DbResult<u32> {
    let agora = DbTime::now();
    let mut tx = db.begin_write().await?;
    let mut total = 0;
    for a in alteracoes {
        if gravar_alteracao(&mut tx, a, agora).await? {
            total += 1;
        }
    }
    tx.commit().await?;
    Ok(total)
}

// ============================================================
// Entrada da nota de compra
// ============================================================

/// Na entrada da nota: grava CEST e origem da nota do fornecedor e, se o produto ainda não tem grupo
/// tributário, escolhe um pelo classificador (fica marcado como "a revisar"). Chamado dentro da transação
/// da entrada.
pub(crate) async fn atualizar_pela_compra(
    conn: &mut SqliteConnection,
    product_id: &str,
    compra: &ItemCompra,
    agora: DbTime,
) -> DbResult<()> {
    #[derive(FromRow)]
    struct Atual {
        name: String,
        ncm: Option<String>,
        price: f64,
        #[sqlx(rename = "kdsStation")]
        kds_station: String,
        #[sqlx(rename = "fiscalGroupId")]
        fiscal_group_id: Option<String>,
    }
    let Some(atual) = sqlx::query_as::<_, Atual>(
        r#"SELECT "name", "ncm", CAST("price" AS REAL) AS "price", "kdsStation", "fiscalGroupId" FROM "Product" WHERE "id" = ?"#,
    )
    .bind(product_id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(());
    };

    let cest = barerp_core::fiscal_doc::sanitize_cest(&compra.cest);
    let origem = trib::origem_na_revenda(&compra.origem);
    sqlx::query(r#"UPDATE "Product" SET "cest" = COALESCE(?, "cest"), "origem" = COALESCE(?, "origem") WHERE "id" = ?"#)
        .bind(&cest)
        .bind(&origem)
        .bind(product_id)
        .execute(&mut *conn)
        .await?;

    if atual.fiscal_group_id.as_deref().is_some_and(|g| !g.is_empty()) {
        return Ok(());
    }
    let tem_composicao: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "ProductComponent" WHERE "parentProductId" = ?"#)
        .bind(product_id)
        .fetch_one(&mut *conn)
        .await?;
    let usado: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "ProductComponent" WHERE "componentId" = ?"#)
        .bind(product_id)
        .fetch_one(&mut *conn)
        .await?;
    let c = trib::classificar(&FatosProduto {
        nome: atual.name,
        ncm: atual.ncm.unwrap_or_default(),
        tem_composicao: tem_composicao > 0,
        usado_como_insumo: usado > 0,
        vendido: atual.price > 0.0,
        estacao: atual.kds_station,
        compra: Some(compra.clone()),
        ..Default::default()
    });
    let existe: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "FiscalGroup" WHERE "id" = ?"#)
        .bind(c.grupo_id)
        .fetch_one(&mut *conn)
        .await?;
    if existe == 0 {
        return Ok(());
    }
    sqlx::query(
        r#"UPDATE "Product" SET "fiscalGroupId" = ?, "itemType" = ?, "fiscalSource" = ?, "fiscalReviewedAt" = NULL, "updatedAt" = ?
           WHERE "id" = ?"#,
    )
    .bind(c.grupo_id)
    .bind(c.tipo_item.codigo())
    .bind(format!("{} (automático)", compra.descricao_nota))
    .bind(agora)
    .bind(product_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use barerp_core::tributacao::grupo_padrao;

    async fn db_com_produto() -> (Db, String) {
        let db = Db::open_in_memory().await.unwrap();
        let cat = ids::cuid();
        let agora = DbTime::now();
        sqlx::query(r#"INSERT INTO "Category" ("id", "name") VALUES (?, 'Bebidas')"#)
            .bind(&cat)
            .execute(db.pool())
            .await
            .unwrap();
        let id = ids::cuid();
        sqlx::query(
            r#"INSERT INTO "Product" ("id", "name", "price", "categoryId", "ncm", "cfop", "createdAt", "updatedAt")
               VALUES (?, 'Heineken', 12, ?, '22030000', '6102', ?, ?)"#,
        )
        .bind(&id)
        .bind(&cat)
        .bind(agora)
        .bind(agora)
        .execute(db.pool())
        .await
        .unwrap();
        (db, id)
    }

    #[tokio::test]
    async fn grupo_guarda_a_classificacao_do_ibs_cbs() {
        let db = Db::open_in_memory().await.unwrap();
        let g = GrupoFiscal { nome: "Pratos".into(), cfop: "5102".into(), cclasstrib: "200.047".into(), ..Default::default() };
        let id = salvar_grupo(&db, &g).await.unwrap();
        let lido = |db: Db, id: String| async move { listar_grupos(&db).await.unwrap().into_iter().find(|x| x.id == id).unwrap() };
        assert_eq!(lido(db.clone(), id.clone()).await.cclasstrib, "200047");
        // Alterar e limpar
        salvar_grupo(&db, &GrupoFiscal { id: id.clone(), cclasstrib: "000001".into(), ..g.clone() }).await.unwrap();
        assert_eq!(lido(db.clone(), id.clone()).await.cclasstrib, "000001");
        salvar_grupo(&db, &GrupoFiscal { id: id.clone(), cclasstrib: String::new(), ..g.clone() }).await.unwrap();
        assert_eq!(lido(db.clone(), id.clone()).await.cclasstrib, "");
        // Tamanho errado é recusado
        let erro = salvar_grupo(&db, &GrupoFiscal { cclasstrib: "2000".into(), ..g.clone() }).await.unwrap_err();
        assert!(erro.to_string().contains("6 dígitos"), "{erro}");
        // Grupos padrão nascem sem classificação (usam a padrão da configuração)
        assert!(listar_grupos(&db).await.unwrap().iter().filter(|x| x.id != id).all(|x| x.cclasstrib.is_empty()));
    }

    #[tokio::test]
    async fn grupos_padrao_criados_uma_vez() {
        let db = Db::open_in_memory().await.unwrap();
        let g = listar_grupos(&db).await.unwrap();
        assert_eq!(g.len(), trib::grupos_padrao().len());
        assert_eq!(g[0].id, grupo_padrao::BEBIDAS_FRIAS_ST);
        criar_grupos_padrao(db.pool()).await.unwrap();
        assert_eq!(listar_grupos(&db).await.unwrap().len(), g.len());
    }

    #[tokio::test]
    async fn salvar_e_excluir_grupo() {
        let (db, prod) = db_com_produto().await;
        let mut g = GrupoFiscal { nome: "Tabacaria".into(), cfop: "5.405".into(), csosn: "500".into(), pis_cst: "05".into(), cofins_cst: "05".into(), ..Default::default() };
        let id = salvar_grupo(&db, &g).await.unwrap();
        let salvo = listar_grupos(&db).await.unwrap().into_iter().find(|x| x.id == id).unwrap();
        assert_eq!(salvo.cfop, "5405");
        g.id = id.clone();
        g.validado = true;
        salvar_grupo(&db, &g).await.unwrap();
        assert!(listar_grupos(&db).await.unwrap().iter().any(|x| x.id == id && x.validado));
        // CFOP interestadual não é aceito como CFOP de venda do grupo
        assert!(salvar_grupo(&db, &GrupoFiscal { cfop: "6102".into(), ..g.clone() }).await.is_err());

        aplicar(&db, &[AlteracaoFiscal { product_id: prod.clone(), grupo_id: Some(id.clone()), ..Default::default() }]).await.unwrap();
        assert!(excluir_grupo(&db, &id).await.is_err());
        assert_eq!(produtos_por_grupo(&db).await.unwrap().get(&id), Some(&1));
        aplicar(&db, &[AlteracaoFiscal { product_id: prod, grupo_id: Some(String::new()), ..Default::default() }]).await.unwrap();
        excluir_grupo(&db, &id).await.unwrap();
    }

    #[tokio::test]
    async fn aplicar_valida_e_grava() {
        let (db, prod) = db_com_produto().await;
        let erro = aplicar(&db, &[AlteracaoFiscal { product_id: prod.clone(), ncm: Some("123".into()), ..Default::default() }]).await;
        assert!(erro.is_err());
        let n = aplicar(
            &db,
            &[AlteracaoFiscal {
                product_id: prod.clone(),
                tipo_item: Some(TipoItem::Revenda),
                grupo_id: Some(grupo_padrao::BEBIDAS_FRIAS_ST.into()),
                origem: Some("2".into()),
                cest: Some("0302100".into()),
                fonte: "Saneamento".into(),
                revisado: true,
                ..Default::default()
            }],
        )
        .await
        .unwrap();
        assert_eq!(n, 1);
        let lista = produtos_para_saneamento(&db).await.unwrap();
        let p = &lista[0];
        assert_eq!(p.cadastro.grupo_id.as_deref(), Some(grupo_padrao::BEBIDAS_FRIAS_ST));
        assert_eq!((p.cadastro.origem.as_str(), p.cadastro.cest.as_str()), ("2", "0302100"));
        assert_eq!(p.cadastro.tipo_item, Some(TipoItem::Revenda));
        assert!(p.revisado);
        assert_eq!(p.fonte, "Saneamento");
        let cad = cadastros(&db, &[prod.clone()]).await.unwrap();
        assert_eq!(cad[&prod].ncm, "22030000");
    }

    #[tokio::test]
    async fn entrada_da_nota_escolhe_o_grupo() {
        let (db, prod) = db_com_produto().await;
        let compra = ItemCompra {
            descricao_nota: "NF-e 10 de Distribuidora".into(),
            ncm: "22030000".into(),
            cest: "302100".into(),
            cfop: "5405".into(),
            origem: "1".into(),
            icms: "500".into(),
            pis_cst: "04".into(),
            ..Default::default()
        };
        let mut tx = db.begin_write().await.unwrap();
        atualizar_pela_compra(&mut tx, &prod, &compra, DbTime::now()).await.unwrap();
        tx.commit().await.unwrap();
        let p = &produtos_para_saneamento(&db).await.unwrap()[0];
        assert_eq!(p.cadastro.grupo_id.as_deref(), Some(grupo_padrao::BEBIDAS_FRIAS_ST));
        assert_eq!((p.cadastro.cest.as_str(), p.cadastro.origem.as_str()), ("0302100", "2"));
        assert!(!p.revisado);
        assert!(p.fonte.contains("automático"));
    }
}
