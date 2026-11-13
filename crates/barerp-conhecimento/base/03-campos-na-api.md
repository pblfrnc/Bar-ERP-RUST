---
id: 03-campos-na-api
titulo: Como enviar IBS e CBS na API da Focus NFe (NF-e e NFC-e)
fonte: Documentação de campos da Focus NFe e guia da Reforma Tributária
url: https://campos.focusnfe.com.br/nfe/NotaFiscalXML.html
lido_em: 2026-11-12
---

## Onde ficam os campos da reforma na API

A API de NF-e e NFC-e da Focus já aceita os campos da reforma. Os endpoints de emissão não mudaram: os campos novos
entram no mesmo JSON, em três lugares:

- **Item** (`items[]`): situação tributária, classificação, base, alíquotas e valores de IBS, CBS e IS.
- **Cabeçalho da nota**: finalidade (nota de crédito/débito), município do fato gerador, compra governamental.
- **Totais da nota**: somas de IBS, CBS e IS e o valor total com os tributos novos.

A Focus publica uma única documentação de campos para NF-e e NFC-e (a página de NFC-e separada não está disponível).
Esta base tem os 137 campos marcados como "reforma tributária" nessa documentação: 99 de item, 13 de cabeçalho e 25
de totais.

## Campos mínimos de IBS/CBS no item

Para uma venda tributada comum, o item leva:

- `ibs_cbs_situacao_tributaria` (tag CST, 3 dígitos, obrigatório): código da situação tributária do IBS/CBS.
- `ibs_cbs_classificacao_tributaria` (tag cClassTrib, 6 dígitos, obrigatório): classificação tributária. Os três
  primeiros dígitos são o CST.
- `ibs_cbs_base_calculo` (vBC): base de cálculo do IBS e da CBS.
- `ibs_uf_aliquota` (pIBSUF) e `ibs_uf_valor` (vIBSUF): IBS da UF.
- `ibs_mun_aliquota` (pIBSMun) e `ibs_mun_valor` (vIBSMun): IBS do Município.
- `ibs_valor_total` (vIBS): IBS da UF + IBS do Município.
- `cbs_aliquota` (pCBS) e `cbs_valor` (vCBS): CBS.

Exemplo de item no ano de teste (base de R$ 500,00), com os valores usados pela Focus: situação `000`,
classificação `000001`, base 500, `cbs_aliquota` 0.9, `cbs_valor` 4.5, `ibs_uf_aliquota` 0.1, `ibs_uf_valor` 0.5,
`ibs_mun_aliquota` 0, `ibs_mun_valor` 0, `ibs_valor_total` 0.5.

## Totais de IBS/CBS no cabeçalho da nota

O exemplo de NF-e da Focus (dois itens, total de R$ 700,00) envia no cabeçalho:

- `ibs_cbs_base_calculo` (vBCIBSCBS): 700, soma das bases dos itens.
- `cbs_valor_total` (vCBS): 6.3.
- `ibs_uf_valor_total` (vIBSUF): 0.7.
- `ibs_valor_total` (vIBS): 0.7.
- `ibs_cbs_is_valor_total` (vNFTot): 7, descrito como "valor total da NF-e com IBS / CBS / IS".

O campo `ibs_cbs_is_valor_total` (vNFTot) é, pela NT 2025.002 (regra W60-10), a soma do valor total dos itens
(`valor_total_item`). Em 2026 é igual ao total da nota e a partir de 2027 inclui IBS e CBS. O exemplo da Focus envia
7 (só CBS + IBS), o que não bate com a NT; o BarERP segue a NT. A regra está marcada como implementação futura na
SEFAZ, então o exemplo da Focus pode não ter sido rejeitado.

Não foi confirmado se a Focus calcula os totais sozinha quando eles são omitidos. O exemplo oficial envia todos.

## Nomes iguais em níveis diferentes

`ibs_valor_total` e `ibs_cbs_base_calculo` existem no item e também nos totais da nota, com tags XML diferentes
(no item: vIBS e vBC; no total: vIBS e vBCIBSCBS). No JSON a posição decide: dentro de `items[]` é do item, fora é
da nota.

Várias tags XML se repetem em grupos diferentes (pDif, vDif, pDevTrib, vDevTrib, pRedAliq, pAliqEfet aparecem no
IBS da UF, no IBS do Município e na CBS). O nome do campo na API (prefixo `ibs_uf_`, `ibs_mun_` ou `cbs_`) é o que
diferencia.

## Redução de alíquota

Quando a classificação tem redução (CST 200, por exemplo), cada tributo leva o percentual de redução e a alíquota
efetiva:

- IBS da UF: `ibs_uf_percentual_reducao_aliquota` (pRedAliq) e `ibs_uf_aliquota_efetiva` (pAliqEfet).
- IBS do Município: `ibs_mun_percentual_reducao_aliquota` e `ibs_mun_aliquota_efetiva`.
- CBS: `cbs_percentual_reducao_aliquota` e `cbs_aliquota_efetiva`.

O percentual de redução de cada classificação vem da tabela oficial de cClassTrib (colunas de redução de IBS e de
CBS). A alíquota efetiva é a alíquota cheia aplicada da redução: efetiva = alíquota × (1 − redução ÷ 100). Essa
fórmula é a leitura usual do layout, mas a regra de cálculo da NT não foi lida para esta base: valide o resultado
no validador oficial antes de produção.

## Diferimento, devolução (cashback) e doação

- Diferimento: `*_percentual_diferimento` (pDif) e `*_valor_diferido` (vDif), para IBS da UF, IBS do Município e CBS.
- Devolução do tributo, o "cashback" na própria nota (LC 214/25, art. 118): `*_percentual_devolvido` (pDevTrib) e
  `*_valor_tributo_devolvido` (vDevTrib).
- Doação: `ibs_cbs_indicacao_doacao` (indDoacao) com valor 1. A tabela de cClassTrib diz, por código, se o indicador
  é proibido, exigido, ou exigido quando tributado.

## Campos do Imposto Seletivo no item

`is_situacao_tributaria` (CSTIS) e `is_classificacao_tributaria` (cClassTribIS) são obrigatórios quando o grupo do
IS é enviado. Os demais: `is_base_calculo` (vBCIS), `is_aliquota` (pIS, percentual), `is_aliquota_especifica`
(adRemIS, em valor), `is_unidade_tributavel` (uTrib), `is_quantidade_tributavel` (qTrib) e `is_valor` (vIS). O total
da nota é `is_valor_total`.

O IS só tem aplicação a partir de 2027 e as alíquotas não estavam definidas quando o guia da Focus foi escrito.

## Campos novos do cabeçalho da nota

- `finalidade_emissao` (finNFe): ganhou os valores 5 (nota de crédito) e 6 (nota de débito).
- `tipo_nota_debito` (tpNFDebito) e `tipo_nota_credito` (tpNFCredito): motivo da nota de débito ou crédito.
- `ibs_cbs_municipio` (cMunFGIBS): município do fato gerador. Só é preenchido quando `presenca_comprador` (indPres)
  é 5 (operação presencial fora do estabelecimento) e a nota não tem endereço do destinatário nem local de entrega.
- `data_previsao_entrega_bem` (dPrevEntrega): previsão de entrega ou disponibilização do bem.
- `codigo_indicador_operacao_fornecimento` (cIndOp): código do local da operação de fornecimento.
- `tipo_compra_governamental` (tpEnteGov), `perc_reducao_aliquota_compra_governamental` (pRedutor) e
  `tipo_operacao_governamental` (tpOperGov): venda para a administração pública.
- `chaves_acesso_dfe_anteriores` e `chaves_nfe_antecipacao_pagamento`: documentos referenciados.
- `inscricao_suframa_emitente` (ISUFEmit).

## Campos novos no item fora do grupo de tributos

- `valor_total_item` (vItem): valor total do item, sua participação no total da nota. A soma dos itens deve bater
  com o total da nota.
- `chave_acesso_dfe_referenciado` e `numero_item_dfe_referenciado`: item do documento referenciado (usado em
  devolução e em nota de crédito/débito).
- `bem_movel_usado` (indBemMovelUsado): 1 para bem móvel usado.
- `credito_presumido_ibs_zfm_classificacao`: só para a Zona Franca de Manaus.
