---
id: 06-eventos
titulo: Eventos fiscais da Reforma Tributária (NF-e e NFC-e)
fonte: Post "Eventos da Reforma Tributária" do blog da Focus NFe (13/03/2026) e guia da reforma
url: https://focusnfe.com.br/blog/eventos-da-reforma-tributaria/
lido_em: 2026-11-12
---

## O que são os eventos da reforma

A NT 2025.002-RTC v1.34 criou 16 eventos para a apuração de IBS e CBS e um evento genérico de cancelamento de
evento. Eles são registrados no webservice de registro de eventos da NF-e. A NT orienta enviar um evento por vez (o
lote de até 50 eventos pode ser descontinuado).

O post da Focus descreve os eventos, mas não mostra endpoint nem exemplo de JSON da API para eles. Não foi
confirmado quais desses eventos a API da Focus já expõe: consulte a referência em https://doc.focusnfe.com.br/ ou o
suporte antes de implementar.

Os eventos antigos continuam: cancelamento e carta de correção (emitente); ciência da emissão, confirmação da
operação, desconhecimento e operação não realizada (destinatário).

## Eventos do emitente

- **112110** Informação de efetivo pagamento integral, para liberar crédito presumido do adquirente. Campo
  indQuitacao.
- **112120** Importação em ALC/ZFM não convertida em isenção.
- **112130** Perecimento, perda, roubo ou furto durante o transporte contratado pelo fornecedor (frete CIF). Informa
  por item o IBS, a CBS e a quantidade perdida.
- **112140** Fornecimento não realizado com pagamento antecipado. Informa por item o que não foi fornecido.
- **112150** Atualização da data de previsão de entrega. Campo dPrevEntrega (AAAA-MM-DD).

## Eventos do destinatário

- **211110** Solicitação de apropriação de crédito presumido.
- **211120** Destinação de item para consumo pessoal (aquisição sem direito a crédito).
- **211124** Perecimento, perda, roubo ou furto durante o transporte contratado pelo adquirente (frete FOB).
- **211128** Aceite de débito na apuração por emissão de nota de crédito. Campo indAceitacao (0 não, 1 sim).
- **211130** Imobilização de item (bem que vai para o ativo imobilizado). Rejeições citadas: 575, 1096, 1097, 1098,
  1100.
- **211140** Solicitação de apropriação de crédito de combustível. Rejeições citadas: 575, 1096, 1097, 1098, 1101.
- **211150** Solicitação de apropriação de crédito para bens e serviços que dependem de atividade do adquirente.
  Rejeições citadas: 575, 1096, 1097, 1098.

Esses eventos interessam a quem compra e apura crédito de IBS/CBS no regime regular. Um bar no Simples que não
optou pelo regime regular de IBS/CBS não apura esses créditos.

## Eventos de sucessão e do Fisco

- **212110** e **212120**: manifestação da empresa sucessora sobre transferência de crédito de IBS e de CBS.
- **412120** e **412130**: manifestação do Fisco sobre o pedido de transferência de crédito de IBS e de CBS.

## Cancelamento de evento (110001)

O evento **110001** anula um evento já autorizado e deve ser emitido pelo mesmo autor do evento cancelado. Informa
a chave de acesso, o tipo do evento cancelado e o número do protocolo dele. Rejeições citadas: 459, 460, 1113, 1178.

O post da Focus cita os números das rejeições sem descrever o texto de cada uma.
