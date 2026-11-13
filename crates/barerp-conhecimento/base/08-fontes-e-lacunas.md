---
id: 08-fontes-e-lacunas
titulo: Fontes desta base e o que ficou de fora
fonte: Levantamento feito em 12/11/2026
url: https://focusnfe.com.br/guides/reforma-tributaria/
lido_em: 2026-11-12
---

## Fontes lidas

Tudo foi lido em 12/11/2026:

- Guia "Reforma Tributária" da Focus NFe: https://focusnfe.com.br/guides/reforma-tributaria/
- Post "Eventos da Reforma Tributária" da Focus NFe (13/03/2026):
  https://focusnfe.com.br/blog/eventos-da-reforma-tributaria/
- Documentação de campos da NF-e/NFC-e da Focus: https://campos.focusnfe.com.br/nfe/NotaFiscalXML.html e
  https://campos.focusnfe.com.br/nfe/ItemNotaFiscalXML.html
- Tabela de CST e Classificação Tributária do IBS/CBS (SVRS):
  https://dfe-portal.svrs.rs.gov.br/DFE/TabelaClassificacaoTributaria

- NT 2025.002-RTC v1.51, por cópia publicada pela TOTVS (o portal da NF-e recusou o download automático). As regras
  estão em `09-regras-nt-2025-002.md`. Já existem versões 1.52 e 1.53, que não foram lidas.
- Resumo da NT 2026.005 (Simples Nacional) do blog e-Simples Auditoria, de 10/11/2026. A NT original não foi lida.

## O que não foi lido
- A Lei Complementar 214/2025 e seus anexos (listas de NCM da cesta básica, alimentos com redução, etc.).
- A referência de endpoints em doc.focusnfe.com.br (a página é montada por JavaScript e veio sem conteúdo).
- Os guias de NFS-e por município e os campos de CT-e, NFS-e Nacional e NFCom.
- A tabela de crédito presumido (nenhum código dela é aceito em NFC-e na parte conferida).

## Códigos de rejeição da reforma

As rejeições de emissão mais comuns estão em `09-regras-nt-2025-002.md` (1115, 1020 a 1025, 1037, 1104, 1137...).
O post de eventos cita 575, 1096, 1097, 1098, 1100, 1101 para eventos de crédito e 459, 460, 1113, 1178 para
cancelamento de evento, sem o texto. Para os demais, use a mensagem devolvida pela SEFAZ no retorno da Focus.

## Pontos em que as fontes divergem ou estão datadas

- O guia da Focus foi escrito antes de abril de 2026 e fala no futuro de datas que já passaram.
- O post de eventos diz que a conformidade ficou obrigatória em janeiro de 2026; o guia fala em validação ativa a
  partir de abril de 2026.
- A obrigatoriedade para o Simples Nacional aparece de formas diferentes em cada fonte.
- A Focus cita a NT v1.34; a lida foi a v1.51 e já existem a v1.52 e a v1.53.

## Como atualizar esta base

Os textos ficam em `crates/barerp-conhecimento/base/*.md` e os dados em `crates/barerp-conhecimento/dados/*.json`.
A tabela de classificação muda com frequência (a última publicação de código lida era de 30/10/2026): ao atualizar,
baixe de novo a tabela do SVRS e a documentação de campos da Focus, regenere os JSON e ajuste a data `lido_em`.
