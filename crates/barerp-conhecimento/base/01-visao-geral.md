---
id: 01-visao-geral
titulo: Reforma Tributária do Consumo: visão geral
fonte: Guia "Reforma Tributária" da Focus NFe
url: https://focusnfe.com.br/guides/reforma-tributaria/
lido_em: 2026-11-12
---

## Os três tributos novos: CBS, IBS e IS

A reforma cria o IVA dual, formado por dois tributos que incidem juntos sobre a mesma base:

- **CBS** (Contribuição sobre Bens e Serviços): parte federal. Substitui PIS, COFINS e IPI.
- **IBS** (Imposto sobre Bens e Serviços): parte estadual e municipal. Substitui ICMS e ISS. Na nota ele aparece
  dividido em IBS da UF e IBS do Município.
- **IS** (Imposto Seletivo): cobrado à parte sobre produtos selecionados, com alíquotas ainda a definir e aplicação
  a partir de 2027. O guia da Focus não detalha o IS.

Base legal citada pela Focus: Emenda Constitucional 132/2023 e Lei Complementar 214/2025.

## Cronograma da transição (2026 a 2033)

- **2026**: ano de teste. Alíquotas reduzidas, sem recolhimento: CBS 0,9% e IBS 0,1%.
- **2027**: começa a cobrança efetiva da CBS. PIS e Cofins são extintos. Em 2027 e 2028 o IBS fica em 0,05%
  estadual + 0,05% municipal; a alíquota da CBS desses anos ainda seria fixada quando o guia foi escrito.
- **2027 a 2032**: transição progressiva, com ICMS e ISS diminuindo e IBS aumentando.
- **2033**: fim da transição. CBS e IBS integrais, ICMS e ISS extintos.

Durante a transição os tributos antigos continuam na nota: os exemplos da Focus enviam ICMS, PIS e COFINS junto com
os campos novos de IBS e CBS.

## Alíquotas de teste de 2026

No ano de teste a nota de regime normal destaca CBS a 0,9% e IBS a 0,1%, sem recolhimento. No exemplo da Focus o
0,1% do IBS vai inteiro no IBS da UF (`ibs_uf_aliquota` 0.1) e o IBS do Município vai zerado (`ibs_mun_aliquota` 0).

Conta do exemplo: base de R$ 500,00 gera CBS de R$ 4,50 (500 × 0,9%) e IBS de R$ 0,50 (500 × 0,1%).

## Validação ativa de IBS e CBS

Segundo o guia da Focus, a validação ativa dos grupos de IBS e CBS no XML começou em 01/04/2026 (Ato Conjunto
RFB/CGIBS nº 1/2025, de 22/12/2025). A partir daí a nota com grupo de IBS/CBS inconsistente pode ser rejeitada.

Para NF-e e NFC-e a Focus informa: homologação de 29/10/2025 a 24/11/2025, produção em 10/11/2025 e validação ativa
a partir de 04/2026.

O que o guia recomenda: revisar a regra de negócio para as alíquotas 0,9% e 0,1%, testar em homologação e
acompanhar a newsletter da Focus sobre a reforma.

## Como conferir se a nota saiu adequada à reforma

O item da nota precisa trazer o Grupo UB (Tributos sobre Bens e Serviços). No XML autorizado, confira se existem as
tags `<IBS>` e `<CBS>` dentro de cada item.

Ferramentas oficiais indicadas pela Focus:

- Validador da reforma para NF-e e NFC-e: https://dfe-portal.svrs.rs.gov.br/Cff/ValidadorRtcNfe
- Tabela de CST e classificações tributárias: https://dfe-portal.svrs.rs.gov.br/DFE/TabelaClassificacaoTributaria
- Tabela de crédito presumido: https://dfe-portal.svrs.rs.gov.br/DFE/TabelaCreditoPresumido

## Nota técnica que rege NF-e e NFC-e

A NT 2025.002-RTC é a base do layout de NF-e (modelo 55) e NFC-e (modelo 65) para IBS, CBS e IS. A Focus cita a
versão 1.34, publicada em 04/12/2025. A NT não foi lida diretamente para esta base (o portal da NF-e recusou o
download automático), então regras de validação e códigos de rejeição da NT não estão aqui.

Link da NT: https://www.nfe.fazenda.gov.br/portal/exibirArquivo.aspx?conteudo=IwLPdZ67F5M=
