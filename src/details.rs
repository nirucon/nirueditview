//! "My details": the answers forms ask again and again (name, address,
//! phone, e-mail, personnummer...), kept only on this computer in
//! `~/.config/nirueditview/details.toml` (mode 0600, never synced, never
//! logged), put in with a click, and matched to form fields by their names.

/// The details: key, label shown, and words in field names that mean it
/// (lowercase, without spaces, dashes or dots; Swedish and English).
pub const KEYS: [(&str, &str, &[&str]); 11] = [
    (
        "name",
        "Name",
        &[
            "namn",
            "name",
            "fullname",
            "fullstandigtnamn",
            "namnfortydligande",
            "sokandensnamn",
        ],
    ),
    (
        "first",
        "First name",
        &["fornamn", "firstname", "givenname", "tilltalsnamn"],
    ),
    (
        "last",
        "Last name",
        &["efternamn", "lastname", "surname", "familyname"],
    ),
    (
        "address",
        "Address",
        &[
            "adress",
            "address",
            "gatuadress",
            "utdelningsadress",
            "postadress",
            "street",
            "boxadress",
        ],
    ),
    (
        "postcode",
        "Postcode",
        &[
            "postnummer",
            "postnr",
            "postcode",
            "zip",
            "zipcode",
            "postalcode",
        ],
    ),
    ("city", "City", &["ort", "postort", "city", "town", "stad"]),
    (
        "phone",
        "Phone",
        &[
            "telefon",
            "telefonnummer",
            "tel",
            "telnr",
            "phone",
            "mobil",
            "mobilnummer",
            "mobile",
            "dagtid",
        ],
    ),
    (
        "email",
        "E-mail",
        &[
            "epost",
            "epostadress",
            "email",
            "emailaddress",
            "mail",
            "mejl",
        ],
    ),
    (
        "personnummer",
        "Personnummer",
        &[
            "personnummer",
            "personnr",
            "persnr",
            "pnr",
            "personnummersamordningsnummer",
            "samordningsnummer",
            "personalidentitynumber",
            "ssn",
        ],
    ),
    (
        "organisation",
        "Organisation",
        &[
            "organisation",
            "organization",
            "foretag",
            "foretagsnamn",
            "company",
            "arbetsgivare",
            "firma",
        ],
    ),
    (
        "orgnr",
        "Organisation number",
        &[
            "organisationsnummer",
            "orgnr",
            "orgnummer",
            "organisationsnr",
            "companynumber",
        ],
    ),
];

/// One combined answer: "postnummer och ort" wants both.
const POSTCODE_CITY: &[&str] = &[
    "postnummerochort",
    "postnrort",
    "postnummerort",
    "postnrochort",
    "postcodeandcity",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    /// (key, value) in the order of KEYS.
    pub values: Vec<(String, String)>,
}

impl Details {
    pub fn get(&self, key: &str) -> String {
        let v = self
            .values
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default();
        if !v.is_empty() {
            return v;
        }
        // First and last name from the whole name, and back.
        let name = self
            .values
            .iter()
            .find(|(k, _)| k == "name")
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default();
        match key {
            "first" => name
                .rsplit_once(' ')
                .map(|(a, _)| a.to_string())
                .unwrap_or_default(),
            "last" => name
                .rsplit_once(' ')
                .map(|(_, b)| b.to_string())
                .unwrap_or_default(),
            "name" => {
                let (f, l) = (self.get_own("first"), self.get_own("last"));
                format!("{f} {l}").trim().to_string()
            }
            _ => String::new(),
        }
    }

    fn get_own(&self, key: &str) -> String {
        self.values
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let value = value.trim().to_string();
        match self.values.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value,
            None => self.values.push((key.to_string(), value)),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.values.iter().all(|(_, v)| v.trim().is_empty())
    }

    /// The value for a field named `name`, if one fits and is filled in.
    pub fn for_field(&self, name: &str) -> Option<(String, String)> {
        let key = match_key(name)?;
        let v = if key == "postcode_city" {
            format!("{} {}", self.get("postcode"), self.get("city"))
                .trim()
                .to_string()
        } else {
            self.get(key)
        };
        (!v.is_empty()).then(|| (label_of(key).to_string(), v))
    }
}

pub fn label_of(key: &str) -> &'static str {
    if key == "postcode_city" {
        return "Postcode and city";
    }
    KEYS.iter().find(|k| k.0 == key).map(|k| k.1).unwrap_or("")
}

/// Lowercase, åäö as aou, only letters and digits.
pub fn normalise(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'å' | 'ä' | 'á' | 'à' => 'a',
            'ö' | 'ø' | 'ó' => 'o',
            'é' | 'è' => 'e',
            'ü' => 'u',
            c => c,
        })
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// The detail a field's name asks for. Field names like
/// `form1[0].Page1[0].Namn[0]` are read by their last part; a name that is
/// exactly a key word wins over one that only contains it.
pub fn match_key(field_name: &str) -> Option<&'static str> {
    let last = field_name.rsplit('.').next().unwrap_or(field_name);
    let last = last.split('[').next().unwrap_or(last);
    let n = normalise(last);
    if n.is_empty() {
        return None;
    }
    if POSTCODE_CITY.iter().any(|w| n == *w || n.contains(w)) {
        return Some("postcode_city");
    }
    for (key, _, words) in KEYS {
        if words.iter().any(|w| n == *w) {
            return Some(key);
        }
    }
    // Contained: the longest word found wins ("epostadress" is e-mail,
    // not address; "postnummer" is not "ort").
    let mut best: Option<(&str, usize)> = None;
    for (key, _, words) in KEYS {
        for w in words.iter() {
            if w.len() >= 4 && n.contains(w) && best.is_none_or(|b| w.len() > b.1) {
                best = Some((key, w.len()));
            }
        }
    }
    best.map(|b| b.0)
}

pub fn file() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::files::home().join(".config"))
        .join("nirueditview/details.toml")
}

pub fn parse(text: &str) -> Details {
    let mut d = Details::default();
    let table: toml::Table = text.parse().unwrap_or_default();
    for (key, _, _) in KEYS {
        if let Some(v) = table.get(key).and_then(|v| v.as_str()) {
            d.set(key, v);
        }
    }
    d
}

pub fn render(d: &Details) -> String {
    let mut t = toml::Table::new();
    for (key, _, _) in KEYS {
        let v = d.get_own(key);
        if !v.is_empty() {
            t.insert(key.to_string(), toml::Value::String(v));
        }
    }
    format!(
        "# NIRUEDITVIEW: my details, put into forms. Only on this computer.\n{}",
        toml::to_string(&t).unwrap_or_default()
    )
}

pub fn load() -> Details {
    parse(&std::fs::read_to_string(file()).unwrap_or_default())
}

/// Save privately: the folder 0700, the file 0600, written whole.
pub fn save(d: &Details) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let f = file();
    if let Some(dir) = f.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let tmp = f.with_extension("toml.part");
    {
        let mut w = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        w.write_all(render(d).as_bytes())?;
    }
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    std::fs::rename(&tmp, &f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_names_find_their_detail() {
        assert_eq!(match_key("Namn"), Some("name"));
        assert_eq!(match_key("form1[0].Sida1[0].Fornamn[0]"), Some("first"));
        assert_eq!(match_key("Förnamn"), Some("first"));
        assert_eq!(match_key("Efternamn"), Some("last"));
        assert_eq!(match_key("E-postadress"), Some("email"));
        assert_eq!(match_key("e-post"), Some("email"));
        assert_eq!(match_key("Postnummer"), Some("postcode"));
        assert_eq!(match_key("Postnummer och ort"), Some("postcode_city"));
        assert_eq!(match_key("Ort"), Some("city"));
        assert_eq!(match_key("Utdelningsadress"), Some("address"));
        assert_eq!(match_key("Telefon dagtid"), Some("phone"));
        assert_eq!(match_key("Personnummer"), Some("personnummer"));
        assert_eq!(match_key("Organisationsnummer"), Some("orgnr"));
        assert_eq!(match_key("Företagets namn"), Some("organisation"));
        assert_eq!(match_key("email"), Some("email"));
        assert_eq!(match_key("Signature date"), None);
        assert_eq!(match_key("Belopp"), None);
        assert_eq!(match_key(""), None);
    }

    #[test]
    fn details_answer_fields_and_split_the_name() {
        let mut d = Details::default();
        d.set("name", "Ada Augusta Lovelace");
        d.set("postcode", "123 45");
        d.set("city", "Göteborg");
        assert_eq!(d.get("first"), "Ada Augusta");
        assert_eq!(d.get("last"), "Lovelace");
        assert_eq!(d.for_field("Efternamn").unwrap().1, "Lovelace");
        assert_eq!(d.for_field("Postnr och ort").unwrap().1, "123 45 Göteborg");
        assert!(
            d.for_field("Telefon").is_none(),
            "empty details are not offered"
        );
        let mut e = Details::default();
        e.set("first", "Ada");
        e.set("last", "Lovelace");
        assert_eq!(e.get("name"), "Ada Lovelace");
    }

    #[test]
    fn details_are_saved_privately_and_read_back() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nev-details-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut d = Details::default();
        d.set("name", "Åsa Öberg");
        d.set("email", "asa@example.org");
        save(&d).unwrap();
        let f = file();
        assert_eq!(
            std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(f.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        let back = load();
        assert_eq!(back.get("name"), "Åsa Öberg");
        assert_eq!(back.get("email"), "asa@example.org");
        match old {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
