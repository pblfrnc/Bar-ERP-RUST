---
id: 02-simples-nacional
titulo: Reforma Tributária no Simples Nacional
fonte: Guia "Reforma Tributária" da Focus NFe
url: https://focusnfe.com.br/guides/reforma-tributaria/
lido_em: 2026-11-12
---

## Simples Nacional em 2026: precisa mandar IBS e CBS na nota?

A empresa do Simples Nacional continua recolhendo pelo DAS (guia única). Em 2026 o envio dos campos de IBS e CBS na
NF-e e na NFC-e é **facultativo** para o Simples: a nota sai sem eles. A Focus recomenda enviar mesmo assim, com as alíquotas de teste (CBS 0,9% e IBS
0,1%), para que o cliente pessoa jurídica veja os valores e, no futuro, possa se creditar.

## Simples Híbrido (depois de 2026)

Depois de 2026 a empresa do Simples pode optar por recolher IBS e CBS pelo regime regular (débito e crédito) e
manter os demais tributos no DAS. A Focus chama isso de "Simples Híbrido" e avisa que ele exige o envio correto dos
grupos de IBS/CBS no XML.

## Regime tributário e rejeição por alíquota

A Focus recomenda conferir o campo de regime tributário (CRT) junto com os campos de IBS/CBS, porque a combinação
errada causa rejeição por inconsistência de alíquota. O guia não lista os códigos de rejeição.

A NT 2025.002 v1.51 resolve a data: a SEFAZ rejeita a nota sem o grupo de IBS/CBS a partir de 03/08/2026 no regime
normal e a partir de 04/01/2027 no Simples e no MEI. O Simples, porém, tem leiaute próprio (NT 2026.005), descrito em
`09-regras-nt-2025-002.md`, e houve anúncio de adiamento para 01/03/2027 no varejo. Confirme com o contador antes de
ligar o envio.

## Classificações incompatíveis com o Simples

A tabela oficial de classificação tributária traz, para cada cClassTrib, o tipo de receita bruta do Simples
Nacional. Códigos marcados como "Fornecimento incompatível com o Simples Nacional" não devem ser usados por empresa
do Simples. Códigos marcados como "Receita bruta interna sem cálculo de IBS/CBS" entram na receita bruta sem destaque
de IBS/CBS.
