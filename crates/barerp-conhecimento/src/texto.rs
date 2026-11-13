//! Quebra de texto em termos de busca: minúsculas, sem acento, sem palavras vazias e sem o "s" do plural.

/// Palavras que não ajudam a achar nada (já sem acento).
const VAZIAS: &[&str] = &[
    "a", "ao", "aos", "as", "com", "como", "da", "das", "de", "do", "dos", "e", "em", "entre", "essa", "esse", "esta",
    "este", "eu", "foi", "ha", "isso", "ja", "mas", "na", "nas", "no", "nos", "o", "os", "ou", "para", "pela", "pelas",
    "pelo", "pelos", "por", "qual", "quais", "quando", "que", "se", "sem", "ser", "seu", "sua", "sao", "tem", "um",
    "uma", "the",
];

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        outro => outro,
    }
}

/// Reduz plural e singular à mesma forma. É de propósito simples: basta as duas pontas (texto e pergunta)
/// passarem pela mesma regra.
fn raiz(palavra: &str) -> String {
    let n = palavra.chars().count();
    if n > 4 && !palavra.chars().all(|c| c.is_ascii_digit()) {
        // aliquotas → aliquota; reducoes → reducao; bares → bar; municipais → municipal fica de fora (raro aqui)
        if let Some(base) = palavra.strip_suffix("oes") {
            return format!("{base}ao");
        }
        if let Some(base) = palavra.strip_suffix("res") {
            return format!("{base}r");
        }
    }
    if n > 3 {
        if let Some(base) = palavra.strip_suffix('s') {
            if !base.ends_with('s') {
                return base.to_string();
            }
        }
    }
    palavra.to_string()
}

/// Termos de busca de um texto. Nomes de campo com `_` rendem o nome inteiro e cada parte, para que tanto
/// `cbs_aliquota` quanto "alíquota da CBS" encontrem o campo.
pub fn termos(texto: &str) -> Vec<String> {
    let normal: String = texto.to_lowercase().chars().map(sem_acento).collect();
    let mut saida = Vec::new();
    for palavra in normal.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        let palavra = palavra.trim_matches('_');
        if palavra.is_empty() {
            continue;
        }
        if palavra.contains('_') {
            saida.push(palavra.to_string());
        }
        for parte in palavra.split('_') {
            if parte.is_empty() || VAZIAS.contains(&parte) {
                continue;
            }
            // Letra solta não diz nada; número curto diz (CST "000", tipo "07")
            if parte.chars().count() < 2 && !parte.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            saida.push(raiz(parte));
        }
    }
    saida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza_acento_caixa_e_plural() {
        assert_eq!(termos("Alíquotas da CBS"), ["aliquota", "cbs"]);
        assert_eq!(termos("reduções"), termos("REDUÇÃO"));
        assert_eq!(termos("bares e restaurantes"), ["bar", "restaurante"]);
        assert_eq!(termos("bar"), ["bar"]);
    }

    #[test]
    fn nome_de_campo_rende_inteiro_e_partes() {
        assert_eq!(termos("`cbs_aliquota`"), ["cbs_aliquota", "cbs", "aliquota"]);
    }

    #[test]
    fn codigos_ficam_inteiros() {
        assert_eq!(termos("cClassTrib 200047, CST 000 e tipo 07"), ["cclasstrib", "200047", "cst", "000", "tipo", "07"]);
    }

    #[test]
    fn siglas_curtas_sobrevivem() {
        assert_eq!(termos("o IS e o IBS"), ["is", "ibs"]);
        assert_eq!(termos("a e o"), Vec::<String>::new());
    }
}
