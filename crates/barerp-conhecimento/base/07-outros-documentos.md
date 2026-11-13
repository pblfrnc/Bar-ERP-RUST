---
id: 07-outros-documentos
titulo: Reforma Tributária em CT-e, NFS-e, NFCom e fim do SAT
fonte: Guia "Reforma Tributária" da Focus NFe
url: https://focusnfe.com.br/guides/reforma-tributaria/
lido_em: 2026-11-12
---

## SAT e MF-e descontinuados

São Paulo e Ceará descontinuaram o SAT e o MF-e a partir de 01/01/2026. Quem emitia cupom por SAT ou MF-e nesses
estados migra para a NFC-e.

## NFS-e: três cenários por município

- **Cenário A, layout próprio**: o município tem layout e ambiente próprios e acrescentou campos da reforma. A Focus
  padroniza os campos de mesmo significado; as diferenças estão nos guias de cada município.
- **Cenário B, formato nacional em ambiente próprio**: usa os campos do layout nacional no endpoint `v2/nfsen`. Na
  empresa: `habilita_nfsen_producao` false e `habilita_nfse` true.
- **Cenário C, ambiente nacional**: `habilita_nfsen_producao` true e `habilita_nfse` false.

O MEI é sempre obrigado a emitir no ambiente da NFS-e Nacional, em qualquer município.

NFS-e Nacional: Nota Técnica SE/CGNFS-e nº 005, de 19/11/2025; produção em 01/2026; validação ativa a partir de
04/2026. Campos: https://campos.focusnfe.com.br/nfse_nacional/EmissaoDPSXml.html

## CT-e e CT-e OS

Regidos pela NT 2025.001-RTC v1.11a (01/12/2025). Homologação e produção em 20/10/2025, validação ativa a partir de
04/2026. Os campos de IBS/CBS ficam no grupo de tributos do CT-e e usam os mesmos nomes da NF-e
(`ibs_cbs_situacao_tributaria`, `ibs_cbs_classificacao_tributaria`, `ibs_cbs_base_calculo`, `ibs_uf_aliquota`,
`cbs_aliquota`...). Campos: https://campos.focusnfe.com.br/cte_cteos/ConhecimentoTransporteXML.html

## NFCom

Regida pela NT 2025.001-RTC v1.11a (01/12/2025). Produção em 20/10/2025, validação ativa a partir de 04/2026.
Campos: https://campos.focusnfe.com.br/nfcom/NotaFiscalComunicacaoXML.html

O guia da Focus não fala de MDF-e.
