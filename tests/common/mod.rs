pub fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);

    match rest.find('/') {
        Some(start) => rest[start..].to_owned(),
        None => "/".to_owned(),
    }
}
