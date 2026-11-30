//! Tiny reader/writer for Valve's text KeyValues ("VDF") format: libraryfolders.vdf,
//! appmanifest_*.acf, localconfig.vdf. Keeps key order so a rewrite only changes what we edit.
//! Keys are matched case-insensitively, like Steam does.

use anyhow::{bail, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Obj(Obj),
}

/// An ordered list of key/value pairs (duplicate keys are kept).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Obj(pub Vec<(String, Value)>);

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self { Value::Str(s) => Some(s), _ => None }
    }
    pub fn as_obj(&self) -> Option<&Obj> {
        match self { Value::Obj(o) => Some(o), _ => None }
    }
    pub fn as_obj_mut(&mut self) -> Option<&mut Obj> {
        match self { Value::Obj(o) => Some(o), _ => None }
    }
}

impl Obj {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.0.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }
    pub fn obj(&self, key: &str) -> Option<&Obj> {
        self.get(key).and_then(Value::as_obj)
    }
    /// Follow a path of object keys.
    pub fn path(&self, keys: &[&str]) -> Option<&Value> {
        let (first, rest) = keys.split_first()?;
        let v = self.get(first)?;
        if rest.is_empty() { Some(v) } else { v.as_obj()?.path(rest) }
    }
    /// Get or create the child object `key` (replaces a string value of that name).
    pub fn obj_mut_or_insert(&mut self, key: &str) -> &mut Obj {
        let idx = match self.0.iter().position(|(k, _)| k.eq_ignore_ascii_case(key)) {
            Some(i) => {
                if !matches!(self.0[i].1, Value::Obj(_)) {
                    self.0[i].1 = Value::Obj(Obj::default());
                }
                i
            }
            None => {
                self.0.push((key.to_string(), Value::Obj(Obj::default())));
                self.0.len() - 1
            }
        };
        self.0[idx].1.as_obj_mut().expect("just made an object")
    }
    pub fn set_str(&mut self, key: &str, value: &str) {
        match self.get_mut(key) {
            Some(v) => *v = Value::Str(value.to_string()),
            None => self.0.push((key.to_string(), Value::Str(value.to_string()))),
        }
    }
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let i = self.0.iter().position(|(k, _)| k.eq_ignore_ascii_case(key))?;
        Some(self.0.remove(i).1)
    }
}

pub fn parse(text: &str) -> Result<Obj> {
    let mut p = Parser { s: text.trim_start_matches('\u{feff}').as_bytes(), i: 0 };
    let obj = p.obj(true)?;
    Ok(obj)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

enum Tok {
    Str(String),
    Open,
    Close,
    Eof,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"//") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                continue;
            }
            break;
        }
    }

    fn tok(&mut self) -> Result<Tok> {
        self.skip_ws();
        let Some(&c) = self.s.get(self.i) else { return Ok(Tok::Eof) };
        match c {
            b'{' => { self.i += 1; Ok(Tok::Open) }
            b'}' => { self.i += 1; Ok(Tok::Close) }
            b'"' => {
                self.i += 1;
                let mut out = Vec::new();
                loop {
                    let Some(&c) = self.s.get(self.i) else { bail!("VDF: unterminated string") };
                    self.i += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            let Some(&e) = self.s.get(self.i) else { bail!("VDF: bad escape") };
                            self.i += 1;
                            match e {
                                b'n' => out.push(b'\n'),
                                b't' => out.push(b'\t'),
                                b'\\' => out.push(b'\\'),
                                b'"' => out.push(b'"'),
                                other => { out.push(b'\\'); out.push(other); }
                            }
                        }
                        _ => out.push(c),
                    }
                }
                Ok(Tok::Str(String::from_utf8_lossy(&out).into_owned()))
            }
            _ => {
                // Unquoted token (rare; old files). Ends at whitespace or a brace.
                let start = self.i;
                while self.i < self.s.len() && !self.s[self.i].is_ascii_whitespace() && !matches!(self.s[self.i], b'{' | b'}' | b'"') {
                    self.i += 1;
                }
                Ok(Tok::Str(String::from_utf8_lossy(&self.s[start..self.i]).into_owned()))
            }
        }
    }

    /// Skip a `[$WIN32]`-style conditional after a value, if present.
    fn skip_conditional(&mut self) {
        let save = self.i;
        self.skip_ws();
        if self.s.get(self.i) == Some(&b'[') {
            while self.i < self.s.len() && self.s[self.i] != b']' {
                self.i += 1;
            }
            self.i += 1;
        } else {
            self.i = save;
        }
    }

    fn obj(&mut self, top: bool) -> Result<Obj> {
        let mut out = Obj::default();
        loop {
            match self.tok()? {
                Tok::Eof if top => return Ok(out),
                Tok::Eof => bail!("VDF: missing closing brace"),
                Tok::Close if !top => return Ok(out),
                Tok::Close => bail!("VDF: unexpected closing brace"),
                Tok::Open => bail!("VDF: unexpected opening brace"),
                Tok::Str(key) => {
                    self.skip_conditional();
                    match self.tok()? {
                        Tok::Str(v) => { self.skip_conditional(); out.0.push((key, Value::Str(v))) }
                        Tok::Open => { let o = self.obj(false)?; out.0.push((key, Value::Obj(o))) }
                        _ => bail!("VDF: key \"{key}\" has no value"),
                    }
                }
            }
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Serialize the way Steam writes it (tabs, `"key"\t\t"value"`).
pub fn to_string(obj: &Obj) -> String {
    let mut out = String::new();
    write_obj(obj, 0, &mut out);
    out
}

fn write_obj(obj: &Obj, depth: usize, out: &mut String) {
    let ind = "\t".repeat(depth);
    for (k, v) in &obj.0 {
        match v {
            Value::Str(s) => {
                out.push_str(&format!("{ind}\"{}\"\t\t\"{}\"\n", escape(k), escape(s)));
            }
            Value::Obj(o) => {
                out.push_str(&format!("{ind}\"{}\"\n{ind}{{\n", escape(k)));
                write_obj(o, depth + 1, out);
                out.push_str(&format!("{ind}}}\n"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIB: &str = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"157818239"
			"813780"		"45910412883"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
		}
	}
}
"#;

    #[test]
    fn parses_libraryfolders() {
        let v = parse(LIB).unwrap();
        let lf = v.obj("LibraryFolders").unwrap();
        assert_eq!(lf.0.len(), 2);
        assert_eq!(lf.obj("0").unwrap().str("path"), Some(r"C:\Program Files (x86)\Steam"));
        assert_eq!(lf.obj("1").unwrap().str("path"), Some(r"D:\SteamLibrary"));
        assert_eq!(v.path(&["libraryfolders", "0", "apps", "813780"]).and_then(Value::as_str), Some("45910412883"));
        assert!(lf.obj("1").unwrap().obj("apps").unwrap().0.is_empty());
    }

    #[test]
    fn round_trips_exactly() {
        let v = parse(LIB).unwrap();
        assert_eq!(to_string(&v), LIB);
    }

    #[test]
    fn escapes_comments_conditionals() {
        let t = "// comment\n\"a\" { \"q\" \"say \\\"hi\\\"\" \"w\" \"x\" [$WIN32] unq val }";
        let v = parse(t).unwrap();
        let a = v.obj("a").unwrap();
        assert_eq!(a.str("q"), Some("say \"hi\""));
        assert_eq!(a.str("w"), Some("x"));
        assert_eq!(a.str("unq"), Some("val"));
        let back = parse(&to_string(&v)).unwrap();
        assert_eq!(back, v);
    }

    #[test]
    fn edits_keep_order() {
        let mut v = parse(LIB).unwrap();
        let apps = v.obj_mut_or_insert("libraryfolders").obj_mut_or_insert("1").obj_mut_or_insert("apps");
        apps.set_str("813780", "1");
        let s = to_string(&v);
        assert!(s.contains("\t\t\t\"813780\"\t\t\"1\"\n"));
        assert!(s.find("\"0\"").unwrap() < s.find("\"1\"").unwrap());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("\"a\" { \"b\" ").is_err());
        assert!(parse("}").is_err());
    }
}
