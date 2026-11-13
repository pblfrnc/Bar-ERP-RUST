---
id: 05-credito-debito-devolucao
titulo: Notas de crédito, de débito e devolução na reforma
fonte: Guia "Reforma Tributária" e documentação de campos da Focus NFe
url: https://focusnfe.com.br/guides/reforma-tributaria/
lido_em: 2026-11-12
---

## Nota de crédito e nota de débito

A reforma criou duas finalidades novas em `finalidade_emissao` (finNFe):

- **5**: nota de crédito.
- **6**: nota de débito.

Elas servem para ajustar para menos ou para mais o IBS e a CBS de documentos que já existem. Valem
**exclusivamente** para IBS/CBS: ICMS, IPI, ISS e os demais tributos antigos ficam fora dessas notas.

## Tipos de nota de débito (tipo_nota_debito)

Campo `tipo_nota_debito`, tag tpNFDebito:

- 01: transferência de créditos para cooperativas
- 02: anulação de crédito por saídas imunes/isentas
- 03: débitos de notas fiscais não processadas na apuração
- 04: multa e juros
- 05: transferência de crédito na sucessão
- 06: pagamento antecipado
- 07: perda em estoque (perecimento, perda, furto, roubo)
- 08: desenquadramento do Simples Nacional

## Tipos de nota de crédito (tipo_nota_credito)

Campo `tipo_nota_credito`, tag tpNFCredito:

- 01: multa e juros
- 02: apropriação de crédito presumido de IBS sobre o saldo devedor na ZFM (art. 450, § 1º, LC 214/25)
- 03: retorno por recusa na entrega ou por não localização do destinatário na tentativa de entrega
- 04: redução de valores
- 05: transferência de crédito na sucessão
- 06: retorno por recusa parcial na entrega

## Devolução passa a referenciar o item

A nota de devolução agora precisa informar o item devolvido, além da chave do documento anterior. No item usam-se
`chave_acesso_dfe_referenciado` (chave de 44 dígitos do documento de origem) e `numero_item_dfe_referenciado`
(número do item no documento de origem).

## Perda de estoque e a reforma

Perda em estoque por perecimento, perda, furto ou roubo tem tratamento próprio: nota de débito do tipo 07. Para
perda durante o transporte existem eventos específicos (ver o documento de eventos). Isso só afeta quem apura IBS e
CBS pelo regime regular, com crédito na entrada.
