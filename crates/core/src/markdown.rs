//! Markdown a HTML seguro: sin HTML crudo del documento ni enlaces ejecutables.

use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag, html};

/// `image` recibe la ruta de cada imagen y devuelve la dirección que puede cargar la vista.
pub fn to_html(src: &str, image: impl Fn(&str) -> Option<String>) -> String {
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH;
    let events = Parser::new_ext(src, opts).map(|e| match e {
        Event::Html(t) | Event::InlineHtml(t) => Event::Text(t),
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
            let ok = link_type == LinkType::Email || safe_link(&dest_url);
            Event::Start(Tag::Link {
                link_type,
                dest_url: if ok { dest_url } else { CowStr::Borrowed("#") },
                title,
                id,
            })
        }
        Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
            let url = image(&dest_url).unwrap_or_default();
            Event::Start(Tag::Image { link_type, dest_url: url.into(), title, id })
        }
        e => e,
    });
    let mut out = String::with_capacity(src.len() * 3 / 2);
    html::push_html(&mut out, events);
    out
}

fn safe_link(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:") || l.starts_with('#')
}

#[test]
fn html_seguro_y_con_formulas() {
    let h = to_html(
        "# T\ntexto\n- a\n\n<script>x</script>\n\n<b onclick=x>b</b> [j](javascript:alert(1)) ![i](foto.png)\n\n$x^2$\n\n$$y$$",
        |p| Some(format!("ok:{p}")),
    );
    assert!(h.contains("<h1>T</h1>") && h.contains("<li>a</li>"), "{h}");
    assert!(!h.contains("<script") && !h.contains("<b ") && !h.contains("javascript:"), "{h}");
    assert!(h.contains("src=\"ok:foto.png\""), "{h}");
    assert!(h.contains("math math-inline") && h.contains("math math-display"), "{h}");
}
