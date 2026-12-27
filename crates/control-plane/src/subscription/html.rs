//! Landing page for browsers: status, quota, QR code and one-click install buttons.
//! Every dynamic value is HTML-escaped; no external resources are loaded.

use super::encode::{html_escape as esc, percent_encode};
use chrono::{DateTime, Utc};
use serde_json::Value;

pub struct PageData<'a> {
    pub brand: &'a str,
    pub username: &'a str,
    pub status: &'a str,
    pub used_bytes: i64,
    pub limit_bytes: i64,
    pub expire_at: Option<DateTime<Utc>>,
    pub sub_url: &'a str,
    /// Number of servers available to this user.
    pub servers: usize,
    pub announce: Option<&'a str>,
    pub support_url: Option<&'a str>,
    pub app_links: &'a Value,
}

/// Inline SVG QR code of `data`.
pub fn qr_svg(data: &str) -> Option<String> {
    use qrcode::{render::svg, QrCode};
    let code = QrCode::new(data.as_bytes()).ok()?;
    let image = code
        .render::<svg::Color>()
        .min_dimensions(220, 220)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    // Drop the XML prolog so the SVG can be embedded in HTML.
    image.find("<svg").map(|i| image[i..].to_owned())
}

pub fn fmt_bytes(bytes: i64) -> String {
    const UNITS: [&str; 5] = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    let mut value = bytes.max(0) as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", value as i64, UNITS[0])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

fn status_label(status: &str) -> (&'static str, &'static str) {
    match status {
        "active" => ("Активна", "ok"),
        "disabled" => ("Отключена", "bad"),
        "expired" => ("Истекла", "bad"),
        "traffic_exceeded" => ("Трафик исчерпан", "bad"),
        _ => ("Неизвестно", "bad"),
    }
}

fn download_link(links: &Value, key: &str) -> String {
    match links.get(key).and_then(Value::as_str) {
        Some(url) if url.starts_with("https://") || url.starts_with("http://") => {
            format!(
                r#" <a class="dl" href="{}" rel="noopener noreferrer">Скачать</a>"#,
                esc(url)
            )
        }
        _ => String::new(),
    }
}

pub fn render(d: &PageData<'_>) -> String {
    let (label, tone) = status_label(d.status);
    let usable = d.status == "active" && d.servers > 0;

    let traffic = if d.limit_bytes > 0 {
        let pct = (d.used_bytes.max(0) as f64 / d.limit_bytes as f64 * 100.0).clamp(0.0, 100.0);
        format!(
            r#"<div class="bar"><span style="width:{pct:.1}%"></span></div><div class="muted">{} из {} ({pct:.0}%)</div>"#,
            esc(&fmt_bytes(d.used_bytes)),
            esc(&fmt_bytes(d.limit_bytes)),
        )
    } else {
        format!(
            r#"<div class="muted">{} (без лимита)</div>"#,
            esc(&fmt_bytes(d.used_bytes))
        )
    };
    let expiry = match d.expire_at {
        Some(t) => esc(&t.format("%d.%m.%Y %H:%M UTC").to_string()),
        None => "Бессрочно".to_owned(),
    };
    let announce = d
        .announce
        .map(|a| format!(r#"<div class="note">{}</div>"#, esc(a)))
        .unwrap_or_default();
    let support = d
        .support_url
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(|u| format!(r#"<p class="muted">Поддержка: <a href="{0}" rel="noopener noreferrer">{0}</a></p>"#, esc(u)))
        .unwrap_or_default();

    let install = if usable {
        let name = percent_encode(d.brand);
        let url_enc = percent_encode(d.sub_url);
        format!(
            r#"<h2>Установка в один клик</h2>
<div class="apps">
<div><a class="btn" href="{happ}">Happ</a>{happ_dl}</div>
<div><a class="btn" href="{hiddify}">Hiddify</a>{hiddify_dl}</div>
<div><a class="btn" href="{v2rayng}">v2rayNG</a>{v2rayng_dl}</div>
</div>
<h2>QR-код</h2>
<div class="qr">{qr}</div>
<h2>Ссылка подписки</h2>
<div class="link"><code id="u">{url}</code><button id="copy" type="button">Копировать</button></div>"#,
            happ = esc(&format!("happ://add/{}", d.sub_url)),
            hiddify = esc(&format!("hiddify://import/{}#{name}", d.sub_url)),
            v2rayng = esc(&format!("v2rayng://install-sub/?url={url_enc}&name={name}")),
            happ_dl = download_link(d.app_links, "happ"),
            hiddify_dl = download_link(d.app_links, "hiddify"),
            v2rayng_dl = download_link(d.app_links, "v2rayng"),
            qr = qr_svg(d.sub_url).unwrap_or_default(),
            url = esc(d.sub_url),
        )
    } else {
        String::from(r#"<p class="muted">Подписка сейчас недоступна. Обратитесь в поддержку.</p>"#)
    };

    format!(
        r#"<!doctype html>
<html lang="ru"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow"><title>{brand}</title>
<style>
:root{{--bg:#f5f6f8;--card:#fff;--fg:#14171c;--muted:#6b7280;--ok:#16a34a;--bad:#dc2626;--accent:#2563eb;--line:#e5e7eb}}
@media(prefers-color-scheme:dark){{:root{{--bg:#0f1216;--card:#181c22;--fg:#eceff4;--muted:#9aa4b2;--line:#2a313b}}}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--bg);color:var(--fg);font:16px/1.5 system-ui,sans-serif}}
main{{max-width:520px;margin:0 auto;padding:20px}}.card{{background:var(--card);border:1px solid var(--line);border-radius:14px;padding:20px}}
h1{{margin:0 0 4px;font-size:22px}}h2{{font-size:15px;margin:22px 0 8px;color:var(--muted);font-weight:600}}
.badge{{display:inline-block;padding:2px 10px;border-radius:99px;font-size:13px;color:#fff}}.badge.ok{{background:var(--ok)}}.badge.bad{{background:var(--bad)}}
.muted{{color:var(--muted);font-size:14px}}.row{{display:flex;justify-content:space-between;gap:12px;margin:10px 0}}
.bar{{height:8px;background:var(--line);border-radius:99px;overflow:hidden;margin-top:6px}}.bar span{{display:block;height:100%;background:var(--accent)}}
.apps{{display:grid;gap:8px}}.btn{{display:inline-block;padding:10px 16px;border-radius:10px;background:var(--accent);color:#fff;text-decoration:none;font-weight:600}}
.dl{{margin-left:10px;font-size:14px;color:var(--accent)}}.qr{{text-align:center;background:#fff;border-radius:10px;padding:8px}}.qr svg{{max-width:100%;height:auto}}
.link{{display:flex;gap:8px;align-items:center}}code{{flex:1;overflow-wrap:anywhere;font-size:12px;background:var(--bg);padding:8px;border-radius:8px}}
button{{padding:8px 12px;border-radius:8px;border:1px solid var(--line);background:var(--card);color:var(--fg);cursor:pointer}}
.note{{margin:12px 0;padding:10px 12px;border-radius:10px;background:#fef3c7;color:#78350f}}
</style></head><body><main><div class="card">
<h1>{brand}</h1><div class="muted">{user}</div>
<div class="row"><span>Статус</span><span class="badge {tone}">{label}</span></div>
{announce}
<div class="row"><span>Трафик</span><span></span></div>{traffic}
<div class="row"><span>Действует до</span><span>{expiry}</span></div>
{install}
{support}
</div></main>
<script>
var b=document.getElementById('copy');if(b){{b.onclick=function(){{var t=document.getElementById('u').textContent;
(navigator.clipboard?navigator.clipboard.writeText(t):Promise.reject()).then(function(){{b.textContent='Скопировано'}},function(){{b.textContent='Выделите и скопируйте вручную'}})}}}}
</script></body></html>
"#,
        brand = esc(d.brand),
        user = esc(d.username),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data<'a>(status: &'a str, links: &'a Value, servers: usize) -> PageData<'a> {
        PageData {
            brand: "Brand <b>",
            username: "<script>alert(1)</script>",
            status,
            used_bytes: 5 * 1024 * 1024 * 1024,
            limit_bytes: 10 * 1024 * 1024 * 1024,
            expire_at: DateTime::from_timestamp(2_000_000_000, 0),
            sub_url: "https://sub.example.com/s/abcdefghijklmnop",
            servers,
            announce: Some("Скоро конец"),
            support_url: Some("https://t.me/support"),
            app_links: links,
        }
    }

    #[test]
    fn active_page_has_buttons_qr_and_escapes_input() {
        let links =
            json!({ "happ": "https://apps.example.com/happ", "hiddify": "javascript:alert(1)" });
        let html = render(&data("active", &links, 3));
        assert!(html.contains("happ://add/https://sub.example.com/s/abcdefghijklmnop"));
        assert!(html.contains("hiddify://import/"));
        assert!(html.contains("v2rayng://install-sub/?url=https%3A%2F%2Fsub.example.com"));
        assert!(html.contains("<svg"), "QR code is embedded");
        assert!(html.contains("5.00 ГБ из 10.00 ГБ (50%)"));
        assert!(html.contains("Активна") && html.contains("Скоро конец"));
        assert!(html.contains(r#"href="https://apps.example.com/happ""#));
        assert!(
            !html.contains("javascript:"),
            "non-http download links are dropped"
        );
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)"));
        assert!(html.contains("Brand &lt;b&gt;"));
    }

    #[test]
    fn inactive_page_hides_install_controls() {
        let links = json!({});
        for (status, label) in [
            ("expired", "Истекла"),
            ("disabled", "Отключена"),
            ("traffic_exceeded", "Трафик исчерпан"),
        ] {
            let html = render(&data(status, &links, 3));
            assert!(html.contains(label));
            assert!(
                !html.contains("happ://") && !html.contains("<svg"),
                "{status} must not expose the link"
            );
        }
        assert!(
            !render(&data("active", &links, 0)).contains("happ://"),
            "no servers, no install"
        );
    }

    #[test]
    fn unlimited_and_formatting() {
        let links = json!({});
        let mut d = data("active", &links, 1);
        d.limit_bytes = 0;
        d.expire_at = None;
        let html = render(&d);
        assert!(html.contains("без лимита") && html.contains("Бессрочно"));
        assert_eq!(fmt_bytes(0), "0 Б");
        assert_eq!(fmt_bytes(1536), "1.50 КБ");
        assert_eq!(fmt_bytes(-5), "0 Б");
        assert!(qr_svg("https://x/s/abc").unwrap().starts_with("<svg"));
    }
}
