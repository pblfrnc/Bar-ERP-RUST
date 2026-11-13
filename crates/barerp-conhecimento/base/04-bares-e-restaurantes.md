---
id: 04-bares-e-restaurantes
titulo: Classificação tributária do IBS/CBS para bares e restaurantes
fonte: Tabela de CST e Classificação Tributária do IBS/CBS (Portal da Conformidade Fácil, SVRS)
url: https://dfe-portal.svrs.rs.gov.br/DFE/TabelaClassificacaoTributaria
lido_em: 2026-11-12
---

## Como funciona o CST e o cClassTrib

Cada item da nota recebe um CST do IBS/CBS (3 dígitos) e uma classificação tributária, o cClassTrib (6 dígitos). Os
três primeiros dígitos do cClassTrib são o CST. A tabela oficial tinha 18 CSTs e 173 classificações quando foi lida
(última publicação de código em 30/10/2026), e ela muda: códigos ganham vigência, percentuais e novos documentos.

Para cada cClassTrib a tabela informa: percentual de redução do IBS e da CBS, tipo de alíquota, em quais documentos
o código pode ser usado (NF-e, NFC-e...), tratamento na receita bruta do Simples, regra do indicador de doação e o
artigo da LC 214/2025.

Dos 173 códigos, só 40 são aceitos em NFC-e. Usar em NFC-e um código que só vale para NF-e é motivo de rejeição.

## Lista dos CSTs de IBS/CBS

- 000 Tributação integral
- 010 Tributação com alíquotas uniformes
- 011 Tributação com alíquotas uniformes reduzidas
- 200 Alíquota reduzida
- 220 Alíquota fixa
- 221 Alíquota fixa proporcional
- 222 Redução de base de cálculo
- 400 Isenção
- 410 Imunidade e não incidência
- 510 Diferimento
- 515 Diferimento com redução de alíquota
- 550 Suspensão
- 620 Tributação monofásica
- 800 Transferência de crédito
- 810 Ajuste de IBS na ZFM
- 811 Ajustes
- 820 Tributação em documento específico
- 830 Exclusão da base de cálculo

Os CSTs 400, 410, 620, 800, 810, 811 e 820 não exigem o grupo de tributação (alíquota e valor) no item.

## Código específico de bares e restaurantes: 200047

O cClassTrib **200047** ("Bares e Restaurantes, observado o art. 275 da Lei Complementar nº 214, de 2025") tem CST
200 (alíquota reduzida), redução de **40%** no IBS e **40%** na CBS, alíquota do tipo padrão, e é aceito em NF-e e
em NFC-e. No Simples conta como receita bruta interna.

Com as alíquotas de teste de 2026, uma venda de R$ 100,00 nesse código ficaria: CBS efetiva de 0,54% (0,9% com 40%
de redução) = R$ 0,54; IBS efetivo de 0,06% (0,1% com 40% de redução) = R$ 0,06. O item leva o percentual de redução
e a alíquota efetiva de cada tributo.

O que a tabela não responde, e precisa do contador: quais itens do cardápio entram no regime do art. 275. A lei não
foi lida para esta base. Em especial, confirme o tratamento de bebidas alcoólicas e de produtos revendidos sem
preparo, que podem ficar fora do regime específico e cair na tributação integral (000001) ou em outro código.

## Gorjeta e taxa de intermediação fora da base

Dois códigos de CST 410 (não incidência), aceitos em NFC-e, tratam do fornecimento de alimentação (art. 274 da LC
214/2025):

- **410019**: exclusão da gorjeta da base de cálculo no fornecimento de alimentação.
- **410020**: exclusão do valor de intermediação (aplicativos de entrega, por exemplo) da base de cálculo no
  fornecimento de alimentação.

Os dois têm alíquota do tipo "sem alíquota" e contam como receita bruta interna no Simples. A forma de lançar a
gorjeta na nota (item próprio com esse código, ou só abatimento da base) não está descrita nas fontes lidas:
confirme com o contador e teste no validador.

## Outros códigos úteis para um bar (aceitos em NFC-e)

- **000001**: situações tributadas integralmente pelo IBS e CBS. É o código padrão, usado nos exemplos da Focus.
- **200003**: produtos da Cesta Básica Nacional de Alimentos (Anexo I da LC 214), redução de 100%.
- **200014**: hortícolas, frutas e ovos do Anexo XV, não cozidos, redução de 100%.
- **200034**: alimentos para consumo humano do Anexo VII, redução de 60%.
- **200035**: produtos de higiene pessoal e limpeza do Anexo VIII, redução de 60%.
- **410001**: bonificações que constem do documento fiscal e não dependam de evento posterior.
- **410003**: doações e amostras grátis de bens que não geraram crédito ao doador (exige indicador de doação).
- **410026**: doações e amostras grátis com anulação do crédito apropriado pelo doador (exige indicador de doação).
- **410029**: operações não sujeitas a IBS/CBS, alcançadas apenas por obrigação acessória do ICMS.
- **410999**: operações não onerosas sem previsão de tributação, não especificadas antes.
- **620006**: tributação monofásica sobre combustíveis cobrada anteriormente (único monofásico aceito em NFC-e;
  não se aplica a bebidas).

Os códigos 200003, 200014, 200034 e 200035 dependem do NCM do produto constar no anexo correspondente da lei.

## Monofásico de bebidas não vira monofásico de IBS/CBS

No sistema antigo, cerveja, refrigerante e água têm PIS/COFINS monofásico e muitas vezes ICMS-ST. Na tabela de
IBS/CBS o CST 620 (tributação monofásica) só tem códigos de combustíveis. Ou seja: a classificação de IBS/CBS de uma
bebida não é derivada do CST de PIS/COFINS dela. Durante a transição o item leva os dois mundos: ICMS, PIS e COFINS
como hoje, e mais o CST/cClassTrib de IBS/CBS.

Bebidas alcoólicas e açucaradas são candidatas ao Imposto Seletivo a partir de 2027. As fontes lidas não trazem as
alíquotas nem a lista de produtos do IS: trate como ponto em aberto.
