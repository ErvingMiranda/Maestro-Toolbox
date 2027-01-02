//! Qué se le puede dar a Maestro. Lo muestra la ventana al pulsar «?».

#[derive(serde::Serialize)]
pub struct Entry {
    pub title: &'static str,
    pub about: &'static str,
    pub examples: &'static [&'static str],
}

const fn entry(title: &'static str, about: &'static str, examples: &'static [&'static str]) -> Entry {
    Entry { title, about, examples }
}

pub const GUIDE: [Entry; 14] = [
    entry(
        "Un archivo",
        "Ábrelo con el botón Archivo o suéltalo en la ventana. Maestro muestra Markdown, PDF, LaTeX, HTML, CSV, cuadernos de Jupyter, JSON, texto e imágenes; Word, Excel y PowerPoint se abren en su programa.",
        &[],
    ),
    entry(
        "Una cuenta",
        "Escríbela tal cual y verás el resultado mientras tecleas. Enter lo copia.",
        &["(18.5+17)/2", "15000*0.15", "2^10"],
    ),
    entry(
        "Una nota",
        "Una frase de tres palabras o más se guarda como nota. Si es más corta, empieza por «nota».",
        &["comprar pan mañana", "nota wifi"],
    ),
    entry(
        "Una aplicación",
        "Escribe «abrir» y su nombre. En Apps puedes marcar tus favoritas para tenerlas en Inicio.",
        &["abrir calculadora", "apps"],
    ),
    entry(
        "Una rutina",
        "Varios pasos con un solo botón: preparar y abrir un proyecto en la rama que elijas, ejecutar tus scripts o hacer una copia de seguridad. Créalas en Rutinas y ejecútalas también por su nombre. Un archivo .maestro.json que sueltes aquí se abre para revisarlo: importarlo no ejecuta nada.",
        &["rutinas"],
    ),
    entry("Un color", "En hexadecimal, con # o sin él. Te da su valor RGB y una muestra.", &["#7d9f88", "#fa0"]),
    entry(
        "Una fórmula",
        "Como en el cuaderno o en LaTeX. Si tiene incógnitas, la verás dibujada; si no, su resultado.",
        &["x^2 - 3x + 2 = 0", "e^(x/2) + sen(2x)", "sqrt(2)/2", r"\frac{1}{2}"],
    ),
    entry("JSON", "Lo ordena para que se lea y avisa si está mal escrito.", &[r#"{"nombre":"Ana","notas":[9,10]}"#]),
    entry("Un enlace", "Se abre en tu navegador.", &["https://es.wikipedia.org"]),
    entry(
        "Música y videos",
        "Escribe dónde y qué buscas. Spotify se abre en su aplicación si la tienes en Windows; lo demás, en tu navegador. Con --r sale un video al azar: antes, pon tu clave de YouTube en Ajustes.",
        &["spotify las mañanitas", "ytmusic las mañanitas", "youtube gatos", "youtube gatos --r"],
    ),
    entry(
        "Tus clases",
        "Lo que tienes en Moodle: tareas, entregas y asistencia.",
        &["tareas", "asistencia", "tareas demo"],
    ),
    entry(
        "Tu equipo",
        "Cómo va el procesador, qué ocupa el disco y cuánto te queda de tus agentes de código, como Codex, Claude o Copilot.",
        &["equipo", "espacio", "limites"],
    ),
    entry(
        "El aspecto",
        "Seis temas, o el que salga de tu color favorito, y cuatro estilos para leer documentos.",
        &["tema océano", "tema #a58569", "estilo cuaderno", "ajustes"],
    ),
    entry(
        "Maestro",
        "El atajo abre la ventana. Actualizar consulta GitHub y te deja descargar sin instalar.",
        &["atajo", "actualizar"],
    ),
];

#[test]
fn todos_los_ejemplos_se_reconocen() {
    use crate::{Thing, detect};
    for text in GUIDE.iter().flat_map(|e| e.examples) {
        let t = detect(text);
        assert!(!matches!(t, Thing::Empty | Thing::BadJson | Thing::Unknown(..)), "{text}: {t:?}");
    }
    assert!(matches!(detect(GUIDE[1].examples[1]), Thing::Number(_)));
    assert!(matches!(detect(GUIDE[6].examples[0]), Thing::Formula(_)));
}
