//! A deliberately narrow vCard interchange format. Never treats an extension,
//! URL, UID, note, label, or photo as a contact link or external resource.
use super::*;
use api::cards::DeviceCard;
const MAX_CARDS: usize = 32;
fn malformed() -> Error {
    Error::new("Choose a valid UTF-8 vCard 3.0 or 4.0 file with supported contact details.")
}
fn parts(s: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut word = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => word.push(match chars.next().ok_or_else(malformed)? {
                'n' | 'N' => '\n',
                other => other,
            }),
            ';' => {
                out.push(std::mem::take(&mut word));
                if out.len() > 16 {
                    return Err(malformed());
                }
            }
            _ => word.push(c),
        }
    }
    out.push(word);
    Ok(out)
}
fn first(s: &str) -> Result<String> {
    Ok(parts(s)?.join(";"))
}
fn split(s: &str) -> Option<(&str, &str)> {
    let mut quotes = false;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quotes = !quotes;
        }
        if c == ':' && !quotes {
            return Some((&s[..i], &s[i + 1..]));
        }
    }
    None
}
fn score(params: &str) -> u8 {
    for p in params.split(';').skip(1) {
        if let Some(v) = p.strip_prefix("PREF=") {
            if let Ok(i @ 1..=100) = v.trim_matches('"').parse::<u8>() {
                return i;
            }
        } else if p
            .trim_start_matches("TYPE=")
            .trim_matches('"')
            .split(',')
            .any(|x| x == "PREF")
        {
            return 1;
        }
    }
    101
}
fn tel(s: &str) -> Result<String> {
    let text = first(s)?;
    let raw = text.as_bytes();
    if !raw
        .get(..4)
        .is_some_and(|x| x.eq_ignore_ascii_case(b"tel:"))
    {
        return Ok(text);
    }
    let mut dest = Vec::new();
    let mut rest = &raw[4..];
    while let Some((&n, tail)) = rest.split_first() {
        if n == b'%' {
            let hex = std::str::from_utf8(tail.get(..2).ok_or_else(malformed)?)
                .map_err(|_| malformed())?;
            dest.push(u8::from_str_radix(hex, 16).map_err(|_| malformed())?);
            rest = &tail[2..];
        } else {
            dest.push(n);
            rest = tail;
        }
    }
    String::from_utf8(dest).map_err(|_| malformed())
}
#[derive(Default)]
struct Reading {
    version: bool,
    card: DeviceCard,
    fallback: String,
    org: String,
    ranks: [u8; 3],
}
impl Reading {
    fn field(&mut self, line: &str) -> Result<()> {
        let (header, text) = split(line).ok_or_else(malformed)?;
        let head = header.to_ascii_uppercase();
        let key = head.split(';').next().unwrap().rsplit('.').next().unwrap();
        if key == "VERSION" {
            if self.version || !matches!(text.trim(), "3.0" | "4.0") {
                return Err(malformed());
            }
            self.version = true;
            return Ok(());
        }
        if text.trim().is_empty() || !matches!(key, "FN" | "N" | "ORG" | "TEL" | "EMAIL" | "ADR") {
            return Ok(());
        }
        if head.contains("ENCODING=") {
            return Err(Error::new(
                "Encoded text fields are unsupported. Export this contact as a UTF-8 vCard.",
            ));
        }
        let rank = score(&head);
        let card = &mut self.card;
        match key {
            "FN" if card.name.is_empty() => card.name = first(text)?,
            "N" if self.fallback.is_empty() => {
                let name = parts(text)?;
                self.fallback = [3, 1, 2, 0, 4]
                    .into_iter()
                    .filter_map(|i| name.get(i))
                    .map(|x| x.trim())
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            "ORG" if self.org.is_empty() => self.org = parts(text)?.remove(0),
            "TEL" if self.ranks[0] == 0 || self.ranks[0] > rank => {
                card.phone = tel(text)?;
                self.ranks[0] = rank;
            }
            "EMAIL" if self.ranks[1] == 0 || self.ranks[1] > rank => {
                card.email = first(text)?;
                self.ranks[1] = rank;
            }
            "ADR" if self.ranks[2] == 0 || self.ranks[2] > rank => {
                let a = parts(text)?;
                let get = |i: usize| a.get(i).cloned().unwrap_or_default();
                card.street = [get(0), get(1), get(2)]
                    .into_iter()
                    .filter(|s| !s.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                card.city = get(3);
                card.region = get(4);
                card.postal = get(5);
                card.country = get(6);
                self.ranks[2] = rank;
            }
            _ => {}
        }
        Ok(())
    }
    fn finish(mut self) -> Result<DeviceCard> {
        if !self.version {
            return Err(malformed());
        }
        if self.card.name.is_empty() {
            self.card.name = if self.fallback.is_empty() {
                self.org
            } else {
                self.fallback
            };
        }
        private::clean(self.card)
    }
}
pub(super) fn parse(text: &str) -> Result<(Vec<DeviceCard>, bool)> {
    if text.len() > api::MAX_IMPORT || text.contains('\0') {
        return Err(malformed());
    }
    let mut unfolded: Vec<String> = Vec::new();
    let normalized = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    for line in normalized.lines() {
        if let Some(extra) = line.strip_prefix([' ', '\t']) {
            unfolded.last_mut().ok_or_else(malformed)?.push_str(extra);
        } else if !line.is_empty() {
            if unfolded.len() >= 16384 {
                return Err(malformed());
            }
            unfolded.push(line.to_owned());
        }
    }
    let mut open: Option<Reading> = None;
    let mut cards = vec![];
    for line in unfolded {
        if line.eq_ignore_ascii_case("BEGIN:VCARD") {
            if open.is_some() {
                return Err(malformed());
            }
            if cards.len() == MAX_CARDS {
                return Ok((cards, true));
            }
            open = Some(Reading::default());
        } else if line.eq_ignore_ascii_case("END:VCARD") {
            cards.push(open.take().ok_or_else(malformed)?.finish()?);
        } else {
            open.as_mut().ok_or_else(malformed)?.field(&line)?;
        }
    }
    if open.is_some() || cards.is_empty() {
        return Err(malformed());
    }
    Ok((cards, false))
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(';', "\\;")
        .replace(',', "\\,")
}
/// 75 octets per physical line including the continuation marker.
fn line(out: &mut String, s: &str) {
    let mut used = 0;
    for c in s.chars() {
        if used + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}
pub(super) fn format(card: &DeviceCard) -> String {
    let mut out = String::from("BEGIN:VCARD\r\nVERSION:3.0\r\n");
    let name = if card.name.is_empty() {
        "Contact".to_string()
    } else {
        escape(&card.name)
    };
    line(&mut out, &format!("FN:{name}"));
    line(&mut out, &format!("N:{name};;;;"));
    if !card.phone.is_empty() {
        line(&mut out, &format!("TEL:{}", escape(&card.phone)))
    }
    if !card.email.is_empty() {
        line(&mut out, &format!("EMAIL:{}", escape(&card.email)))
    }
    let address = [
        &card.street,
        &card.city,
        &card.region,
        &card.postal,
        &card.country,
    ];
    if address.iter().any(|s| !s.is_empty()) {
        let fields = address
            .iter()
            .map(|s| escape(s))
            .collect::<Vec<_>>()
            .join(";");
        line(&mut out, &format!("ADR:;;{fields}"));
    }
    out.push_str("END:VCARD\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folded_unicode_roundtrip_excludes_identifiers() {
        let mut c = DeviceCard {
            name: "李😀".repeat(34),
            phone: "+1 (555) 0100".into(),
            email: "alice@example.test".into(),
            street: "12 Ave; Suite 1\nFloor 3, Apt \\2".into(),
            city: "A;B".into(),
            country: "CA".into(),
            os_id: "DO-NOT-EXPORT".into(),
            ..Default::default()
        };
        let v = format(&c);
        assert!(!v.contains("DO-NOT-EXPORT"));
        assert!(v.split("\r\n").all(|l| l.len() <= 75));
        c.os_id.clear();
        assert_eq!(parse(&v).unwrap(), (vec![c], false));
    }
    #[test]
    fn supports_v4_apple_groups_and_preferred_and_ignores_links() {
        let rows="\u{feff}BEGIN:VCARD\nVERSION:4.0\nN:Doe;Jane;;;\nTEL:911\nitem1.TEL;TYPE=cell;PREF=1:tel:%2B15550000\nADR;LABEL=\"Town: A\":;Apt. 5;123 Street;LA;CA;90000;USA\nX-PSIBASE:evil\nUID:malicious\nNOTE:not public\nEND:VCARD\nBEGIN:VCARD\nVERSION:3.0\nFN:Example\n Corp\nEND:VCARD";
        let (c, more) = parse(rows).unwrap();
        assert!(!more);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].name, "Jane Doe");
        assert_eq!(c[0].phone, "+15550000");
        assert_eq!(c[0].street, "Apt. 5\n123 Street");
        assert_eq!(c[0].os_id, "");
        assert_eq!(c[1].name, "ExampleCorp");
    }
    #[test]
    fn rejects_bad_framing_and_limits_imports() {
        for bad in [
            "",
            "BEGIN:VCARD\nFN:A\nEND:VCARD",
            "BEGIN:VCARD\nVERSION:3.0\nFN:a\\nEMAIL:x\nEND:VCARD",
            "BEGIN:VCARD\nVERSION:4.0\nFN:Test",
            "BEGIN:VCARD\nVERSION:3.0\nBEGIN:VCARD\n",
        ] {
            assert!(parse(bad).is_err())
        }
        let file = "BEGIN:VCARD\nVERSION:3.0\nFN:Test\nEND:VCARD\n".repeat(33);
        let (cards, more) = parse(&file).unwrap();
        assert_eq!(cards.len(), 32);
        assert!(more);
    }
}
