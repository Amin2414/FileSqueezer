use lopdf::{Document, Object};

fn describe(object: &Object) -> String {
    match object {
        Object::Name(name) => format!("/{}", String::from_utf8_lossy(name)),
        Object::Integer(value) => value.to_string(),
        Object::Real(value) => value.to_string(),
        Object::Boolean(value) => value.to_string(),
        Object::Reference(id) => format!("ref({},{})", id.0, id.1),
        Object::Array(values) => {
            let items: Vec<String> = values.iter().take(6).map(describe).collect();
            format!("[{}]", items.join(" "))
        }
        Object::Dictionary(dict) => {
            let items: Vec<String> = dict
                .iter()
                .take(8)
                .map(|(k, v)| format!("{}={}", String::from_utf8_lossy(k), describe(v)))
                .collect();
            format!("<<{}>>", items.join(" "))
        }
        Object::Stream(stream) => format!("stream({} bytes)", stream.content.len()),
        _ => "?".to_string(),
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("pdf path");
    let doc = Document::load(&path).expect("load pdf");
    let mut seen = 0usize;
    for (id, object) in &doc.objects {
        let Object::Stream(stream) = object else {
            continue;
        };
        let is_image = stream
            .dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map(|name| name == b"Image")
            .unwrap_or(false);
        if !is_image {
            continue;
        }
        seen += 1;
        let filters = stream.filters().unwrap_or_default();
        let filter_names: Vec<String> = filters
            .iter()
            .map(|f| String::from_utf8_lossy(f).to_string())
            .collect();
        let keys: Vec<String> = stream
            .dict
            .iter()
            .map(|(k, v)| format!("{}={}", String::from_utf8_lossy(k), describe(v)))
            .collect();
        println!(
            "#{seen} obj {} len={} filters={:?} :: {}",
            id.0,
            stream.content.len(),
            filter_names,
            keys.join(" ; ")
        );
    }
    println!("total images: {seen}");
}
