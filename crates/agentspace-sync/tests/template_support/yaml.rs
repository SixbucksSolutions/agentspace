//! The YAML that the templates are written in, read into JSON, and what CloudFormation makes of a
//! template for given parameters (E1.19-T01-S01, #0646).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. **A form this does not know MUST fail the
//! test**, never be passed over, so that a line nobody compared cannot hide. A tag is kept as a member
//! of its own: `!Ref X` is `{"!Ref": "X"}`, and `Fn::If` is `{"!If": ...}` as its short form is.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

/// A template, whole.
pub fn parse(text: &str) -> Value {
    let mut lines = Lines {
        all: text.lines().collect(),
        at: 0,
    };
    let value = lines.block(0);
    assert!(lines.next().is_none(), "Line {} is not read", lines.at + 1);
    value
}

struct Lines<'a> {
    all: Vec<&'a str>,
    at: usize,
}

impl<'a> Lines<'a> {
    /// The next line that is neither blank nor a comment, as its indentation and its text.
    fn next(&mut self) -> Option<(usize, &'a str)> {
        while let Some(line) = self.all.get(self.at) {
            let body = line.trim();
            if !body.is_empty() && !body.starts_with('#') {
                return Some((line.len() - line.trim_start().len(), body));
            }
            self.at += 1;
        }
        None
    }

    /// The mapping or the sequence whose lines are at `indent` or, when none is due there, deeper.
    fn block(&mut self, indent: usize) -> Value {
        let (at, body) = self.next().expect("A block has a line");
        assert!(at >= indent, "Line {} is not deep enough", self.at + 1);
        if body.starts_with("- ") {
            self.sequence(at)
        } else {
            self.mapping(at, None)
        }
    }

    fn sequence(&mut self, indent: usize) -> Value {
        let mut items = Vec::new();
        while let Some((at, body)) = self.next().filter(|(at, _)| *at >= indent) {
            let rest = body.strip_prefix("- ").filter(|_| at == indent);
            let rest = rest.unwrap_or_else(|| panic!("Line {} is no item", self.at + 1));
            self.at += 1;
            items.push(match key_of(rest) {
                Some(_) => self.mapping(indent + 2, Some(rest)),
                None => self.value(rest, indent),
            });
        }
        Value::Array(items)
    }

    /// `first` is the entry that stood on a sequence's own line.
    fn mapping(&mut self, indent: usize, first: Option<&'a str>) -> Value {
        let mut map = Map::new();
        let mut entry = first;
        loop {
            let body = match entry.take() {
                Some(body) => body,
                None => match self.next().filter(|(at, _)| *at >= indent) {
                    Some((at, body)) => {
                        assert_eq!(at, indent, "Line {} is too deep", self.at + 1);
                        self.at += 1;
                        body
                    }
                    None => return Value::Object(map),
                },
            };
            let (key, rest) = key_of(body).unwrap_or_else(|| panic!("Line {} has no key", self.at));
            let value = self.value(rest, indent);
            assert!(
                map.insert(key.to_string(), value).is_none(),
                "Line {} names a key again",
                self.at
            );
        }
    }

    /// The value that `rest` begins, whose key or dash is at `indent`.
    fn value(&mut self, rest: &str, indent: usize) -> Value {
        match rest {
            "" => self.block(indent + 1),
            "|" | ">-" => json!(self.scalar(indent, rest == "|")),
            "!If" => tagged("!If", self.block(indent + 1)),
            "!Sub |" => tagged("!Sub", json!(self.scalar(indent, true))),
            _ => {
                let mut flow = Flow { left: rest };
                let value = flow.value(false);
                assert_eq!(flow.left.trim(), "", "Line {} is not read", self.at);
                value
            }
        }
    }

    /// A block scalar's text: its lines as they are, or, folded, joined with spaces.
    fn scalar(&mut self, indent: usize, literal: bool) -> String {
        let mut found: Vec<&str> = Vec::new();
        while let Some(line) = self.all.get(self.at) {
            if !line.trim().is_empty() && line.len() - line.trim_start().len() <= indent {
                break;
            }
            found.push(line);
            self.at += 1;
        }
        while found.last().is_some_and(|l| l.trim().is_empty()) {
            found.pop();
        }
        let first = found.first().expect("A block scalar has a line");
        let deep = first.len() - first.trim_start().len();
        let text: Vec<&str> = found
            .iter()
            .map(|l| {
                assert!(l.trim().is_empty() || l[..deep].trim().is_empty());
                l.get(deep..).unwrap_or_default()
            })
            .collect();
        if literal {
            text.join("\n") + "\n"
        } else {
            text.join(" ")
        }
    }
}

/// The key of `<key>:` or `<key>: <value>`, and what follows it. `None` when `text` starts otherwise.
fn key_of(text: &str) -> Option<(&str, &str)> {
    if text.starts_with(['"', '\'', '{', '[', '!']) {
        return None;
    }
    match text.split_once(": ") {
        Some((key, rest)) => Some((key, rest.trim())),
        None => text.strip_suffix(':').map(|key| (key, "")),
    }
}

fn tagged(tag: &str, value: Value) -> Value {
    Value::Object(Map::from_iter([(tag.to_string(), value)]))
}

/// A value on one line: a flow mapping or sequence, a quoted or a plain text, each after a tag or none.
struct Flow<'a> {
    left: &'a str,
}

impl Flow<'_> {
    fn took(&mut self, start: &str) -> bool {
        self.left = self.left.trim_start();
        match self.left.strip_prefix(start) {
            Some(left) => {
                self.left = left;
                true
            }
            None => false,
        }
    }

    /// `inside` a flow, a plain text ends at a comma or a bracket.
    fn value(&mut self, inside: bool) -> Value {
        for tag in ["!Ref ", "!Sub ", "!If ", "!Equals ", "!Not ", "!GetAtt "] {
            if self.took(tag) {
                return tagged(tag.trim(), self.value(inside));
            }
        }
        if self.took("[") {
            let mut items = Vec::new();
            while !self.took("]") {
                items.push(self.value(true));
                assert!(self.took(",") || self.left.starts_with(']'), "A flow's end");
            }
            return Value::Array(items);
        }
        if self.took("{") {
            let mut map = Map::new();
            while !self.took("}") {
                self.left = self.left.trim_start();
                let (key, left) = self.left.split_once(": ").expect("A flow's key");
                self.left = left;
                let value = self.value(true);
                assert!(map.insert(key.to_string(), value).is_none(), "A key again");
                self.left = self.left.trim_start();
                assert!(self.took(",") || self.left.starts_with('}'), "A flow's end");
            }
            return Value::Object(map);
        }
        for quote in ['"', '\''] {
            if self.took(&quote.to_string()) {
                let (text, left) = self.left.split_once(quote).expect("A quote's end");
                assert!(!text.contains('\\') || quote == '\'', "An escape");
                self.left = left;
                return json!(text);
            }
        }
        let end = match inside {
            true => self.left.find([',', ']', '}']).expect("A flow's end"),
            false => self.left.len(),
        };
        let (text, left) = self.left.split_at(end);
        self.left = left;
        let text = text.trim();
        let plain = !text.is_empty()
            && !text.starts_with(['!', '&', '*', '|', '>', '%', '@', '`', '{', '['])
            && !text.contains(" #")
            && !text.contains(": ");
        assert!(plain, "A plain text of no known form");
        json!(text)
    }
}

/// The resources CloudFormation makes of the template `text` for `given`, every other parameter at its
/// default: by their logical IDs, with each condition decided, and no `Condition` member left. What a
/// `!Ref`, a `!Sub` or a `!GetAtt` gives is left as it is written.
pub fn resources(text: &str, given: &[(&str, &str)]) -> BTreeMap<String, Value> {
    let template = parse(text);
    let decide = |name: &str| {
        let condition = &template["Conditions"][name];
        assert!(!condition.is_null(), "No condition {name}");
        holds(condition, &|parameter| {
            let declared = &template["Parameters"][parameter];
            assert!(!declared.is_null(), "No parameter {parameter}");
            let own = given.iter().find(|(name, _)| *name == parameter);
            own.map(|(_, value)| value.to_string())
                .or_else(|| declared["Default"].as_str().map(str::to_string))
                .unwrap_or_else(|| panic!("{parameter} has no value"))
        })
    };
    let mut made = BTreeMap::new();
    for (name, resource) in template["Resources"].as_object().expect("Resources") {
        let mut resource = resource.as_object().expect("A resource").clone();
        if let Some(condition) = resource.remove("Condition")
            && !decide(condition.as_str().expect("A condition's name"))
        {
            continue;
        }
        let decided = decided(&Value::Object(resource), &decide).expect("A resource stays");
        made.insert(name.clone(), decided);
    }
    made
}

fn holds(condition: &Value, parameter: &dyn Fn(&str) -> String) -> bool {
    if let Some(of) = condition.get("!Not").and_then(Value::as_array) {
        assert_eq!(of.len(), 1);
        return !holds(&of[0], parameter);
    }
    let two = condition["!Equals"].as_array().expect("A condition's form");
    let text = |value: &Value| match value.get("!Ref") {
        Some(name) => parameter(name.as_str().expect("A name")),
        None => value.as_str().expect("A text").to_string(),
    };
    assert_eq!(two.len(), 2);
    text(&two[0]) == text(&two[1])
}

/// `value` with each `!If` in the place of its branch, or `None` for `AWS::NoValue`.
fn decided(value: &Value, decide: &dyn Fn(&str) -> bool) -> Option<Value> {
    if *value == json!({"!Ref": "AWS::NoValue"}) {
        return None;
    }
    match value {
        Value::Object(map) => {
            if let Some(of) = map.get("!If").or_else(|| map.get("Fn::If")) {
                let of = of.as_array().filter(|of| of.len() == 3 && map.len() == 1);
                let of = of.expect("An If's form");
                let taken = decide(of[0].as_str().expect("A condition's name"));
                return decided(&of[if taken { 1 } else { 2 }], decide);
            }
            let kept = map
                .iter()
                .filter_map(|(key, value)| Some((key.clone(), decided(value, decide)?)));
            Some(Value::Object(kept.collect()))
        }
        Value::Array(items) => Some(Value::Array(
            items.iter().filter_map(|i| decided(i, decide)).collect(),
        )),
        _ => Some(value.clone()),
    }
}
