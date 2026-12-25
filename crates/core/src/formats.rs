//! Convierte en HTML seguro lo que no es Markdown: código, tablas CSV y cuadernos de Jupyter.

use crate::markdown;
use serde_json::Value;
use std::fmt::Write;

/// Más filas harían lenta la vista sin ayudar a leer.
const MAX_ROWS: usize = 2000;

/// Extensiones de código y el nombre con que las conoce el resaltador.
const CODE: &[(&str, &str)] = &[
    ("bash", "bash"),
    ("bat", "plaintext"),
    ("c", "c"),
    ("cfg", "ini"),
    ("cpp", "cpp"),
    ("cs", "csharp"),
    ("css", "css"),
    ("go", "go"),
    ("h", "c"),
    ("hpp", "cpp"),
    ("ini", "ini"),
    ("java", "java"),
    ("js", "javascript"),
    ("json", "json"),
    ("jsx", "javascript"),
    ("kt", "kotlin"),
    ("lua", "lua"),
    ("mjs", "javascript"),
    ("php", "php"),
    ("ps1", "plaintext"),
    ("py", "python"),
    ("r", "r"),
    ("rb", "ruby"),
    ("rs", "rust"),
    ("sh", "bash"),
    ("sql", "sql"),
    ("swift", "swift"),
    ("toml", "ini"),
    ("ts", "typescript"),
    ("tsx", "typescript"),
    ("xml", "xml"),
    ("yaml", "yaml"),
    ("yml", "yaml"),
];

pub fn language(ext: &str) -> Option<&'static str> {
    CODE.iter().find(|c| c.0 == ext).map(|c| c.1)
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn code(text: &str, language: &str) -> String {
    format!("<pre><code class=\"language-{language}\">{}</code></pre>", escape(text))
}

/// La primera fila son los títulos. El separador es el que más se repita en ella: Excel en español usa `;`.
pub fn csv(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default();
    let sep = [',', ';', '\t'].into_iter().max_by_key(|s| (first.matches(*s).count(), *s == ',')).unwrap_or(',');
    let rows = records(text, sep);
    let mut out = String::from("<table>");
    for (i, row) in rows.iter().take(MAX_ROWS + 1).enumerate() {
        let tag = if i == 0 { "th" } else { "td" };
        out += "<tr>";
        for cell in row {
            let _ = write!(out, "<{tag}>{}</{tag}>", escape(cell));
        }
        out += "</tr>";
    }
    out += "</table>";
    let hidden = rows.len().saturating_sub(MAX_ROWS + 1);
    if hidden > 0 {
        let _ = write!(out, "<p>Hay {hidden} filas más. Aquí se muestran las primeras {MAX_ROWS}.</p>");
    }
    out
}

/// Entre comillas caben separadores y saltos de línea; una comilla se escribe doble.
fn records(text: &str, sep: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.push(chars.next().unwrap_or('"')),
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

/// Un cuaderno guarda el texto en trozos o en una sola cadena.
fn joined(v: &Value) -> String {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        v => v.as_str().unwrap_or_default().into(),
    }
}

/// Celdas y resultados ya guardados. No ejecuta nada, y el HTML que traiga un resultado se omite.
pub fn notebook(text: &str, image: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let bad = "Este cuaderno está dañado o tiene un formato antiguo.";
    let nb: Value = serde_json::from_str(text).map_err(|_| bad)?;
    let lang = nb["metadata"]["kernelspec"]["language"].as_str().unwrap_or("python");
    let lang = if lang.chars().all(|c| c.is_ascii_alphanumeric()) { lang } else { "plaintext" };
    let mut out = String::new();
    for cell in nb["cells"].as_array().ok_or(bad)? {
        let source = joined(&cell["source"]);
        match cell["cell_type"].as_str() {
            Some("markdown") => out += &markdown::to_html(&source, &image),
            Some("code") => {
                out += &code(&source, lang);
                for o in cell["outputs"].as_array().into_iter().flatten() {
                    out += &output(o);
                }
            }
            _ => out += &format!("<pre class=\"plain\">{}</pre>", escape(&source)),
        }
    }
    Ok(out)
}

fn output(o: &Value) -> String {
    for kind in ["png", "jpeg"] {
        let data: String = joined(&o["data"][format!("image/{kind}")]).split_whitespace().collect();
        let base64 = |c: char| c.is_ascii_alphanumeric() || "+/=".contains(c);
        if !data.is_empty() && data.chars().all(base64) {
            return format!("<img alt=\"Resultado\" src=\"data:image/{kind};base64,{data}\">");
        }
    }
    let text = match (joined(&o["text"]), joined(&o["data"]["text/plain"]), joined(&o["traceback"])) {
        (t, ..) if !t.is_empty() => t,
        (_, t, _) if !t.is_empty() => t,
        (.., t) => t,
    };
    if text.is_empty() { String::new() } else { format!("<pre class=\"output\">{}</pre>", escape(&plain_ansi(&text))) }
}

/// Los errores de Python llegan con colores de terminal.
fn plain_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            chars.by_ref().find(|c| c.is_ascii_alphabetic());
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn tabla_con_comillas_y_punto_y_coma() {
    let h = csv("Curso;Nota\r\n\"Cálculo; II\";\"dijo \"\"bien\"\"\"\n<b>;18,5\n\n");
    assert!(h.starts_with("<table><tr><th>Curso</th><th>Nota</th></tr>"), "{h}");
    assert!(h.contains("<td>Cálculo; II</td><td>dijo &quot;bien&quot;</td>"), "{h}");
    assert!(h.contains("<td>&lt;b&gt;</td><td>18,5</td></tr></table>"), "{h}");
    assert!(csv(&"a,b\n".repeat(MAX_ROWS + 11)).contains("Hay 10 filas más"));
}

#[test]
fn cuaderno_sin_html_ajeno() {
    let nb = r##"{"metadata":{"kernelspec":{"language":"python"}},"cells":[
        {"cell_type":"markdown","source":["# Título\n","$x^2$ <script>1</script>"]},
        {"cell_type":"code","source":"print('<a>')","outputs":[
            {"text":["hola\n"]},
            {"data":{"text/html":"<script>2</script>","text/plain":"tabla"}},
            {"data":{"image/png":"iVBO\n Rw0="}},
            {"data":{"image/png":"x\" onerror=\"alert(1)"}},
            {"traceback":["\u001b[31mValueError\u001b[0m"]}]}]}"##;
    let h = notebook(nb, |_| None).unwrap();
    assert!(h.contains("<h1>Título</h1>") && h.contains("math-inline") && h.contains("language-python"), "{h}");
    assert!(h.contains("print('&lt;a&gt;')") && h.contains("hola") && h.contains(">tabla<"), "{h}");
    assert!(h.contains("base64,iVBORw0=\"") && h.contains(">ValueError<"), "{h}");
    assert!(!h.contains("<script") && !h.contains("onerror"), "{h}");
    assert!(notebook("{}", |_| None).is_err() && notebook("nada", |_| None).is_err());
}
