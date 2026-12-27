//! The rights and the trust of agentspace's two roles, built into the program and filled in for one
//! account and one IAM user (docs/operator.md, aws-roles; D195 R1, D215 S1, U2).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **The files under `infra/` are the roles' one source.** A document is parsed before it is filled,
//! so nothing in a user's name can change its shape, and one that still holds a placeholder MUST NOT
//! be used.

use serde_json::Value;

/// The two roles, in the order they are made, and the names of their profiles.
pub(crate) const RUN_COMMAND: &str = agentspace_operator_api::RUN_COMMAND_PROFILE;
pub(crate) const STACKS: &str = agentspace_operator_api::STACKS_PROFILE;
pub(crate) const ROLES: [&str; 2] = [RUN_COMMAND, STACKS];

const ACCOUNT: &str = "<account-id>";
const USER: &str = "<user-name>";

/// The IAM user the roles are for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct User {
    pub(crate) account: String,
    /// All after `user/` in its ARN, its path included.
    pub(crate) name: String,
}

impl User {
    pub(crate) fn arn(&self) -> String {
        format!("arn:aws:iam::{}:user/{}", self.account, self.name)
    }

    pub(crate) fn role_arn(&self, role: &str) -> String {
        format!("arn:aws:iam::{}:role/{role}", self.account)
    }
}

/// What one role is made with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Documents {
    pub(crate) trust: Value,
    pub(crate) policy: Value,
}

/// `role`'s two documents for `user`, or why a built-in file cannot be used.
pub(crate) fn documents(role: &str, user: &User) -> Result<Documents, String> {
    let (trust, policy): (&[u8], &[u8]) = if role == RUN_COMMAND {
        (
            include_bytes!("../../../../infra/run-command-role-trust.json"),
            include_bytes!("../../../../infra/run-command-role-policy.json"),
        )
    } else {
        (
            include_bytes!("../../../../infra/stacks-role-trust.json"),
            include_bytes!("../../../../infra/stacks-role-policy.json"),
        )
    };
    Ok(Documents {
        trust: filled(trust, user)?,
        policy: filled(policy, user)?,
    })
}

/// A built-in document with its two placeholders filled in, in its strings alone.
fn filled(file: &[u8], user: &User) -> Result<Value, String> {
    let mut document: Value =
        serde_json::from_slice(file).map_err(|_| "it is not JSON".to_string())?;
    if !document.is_object() {
        return Err("it is not a JSON object".to_string());
    }
    fill(&mut document, user)?;
    Ok(document)
}

fn fill(value: &mut Value, user: &User) -> Result<(), String> {
    match value {
        Value::String(text) => {
            // Looked at before the user's name is in it, which may hold any sign.
            whole(&text.replace(ACCOUNT, "").replace(USER, ""))?;
            // The account is digits, so the second placeholder is never made by the first.
            *text = text
                .replace(ACCOUNT, &user.account)
                .replace(USER, &user.name);
        }
        Value::Array(items) => {
            for item in items {
                fill(item, user)?;
            }
        }
        Value::Object(members) => {
            for (name, member) in members.iter_mut() {
                whole(name)?;
                fill(member, user)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Whether nothing is left in `text` that looks like a placeholder.
fn whole(text: &str) -> Result<(), String> {
    if text.contains(['<', '>']) {
        return Err("it holds a placeholder that nothing fills".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str) -> User {
        User {
            account: "000000000000".to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn no_built_in_document_holds_a_placeholder_once_it_is_filled() {
        for role in ROLES {
            let documents = documents(role, &user("someone")).unwrap();
            for document in [&documents.trust, &documents.policy] {
                let text = document.to_string();
                assert!(!text.contains(['<', '>']), "{role}: {text}");
                assert!(text.contains("000000000000"), "{role}: {text}");
            }
        }
    }

    #[test]
    fn each_trust_names_the_one_user_and_no_other() {
        for role in ROLES {
            let trust = documents(role, &user("teams/red/someone")).unwrap().trust;
            let statements = trust["Statement"].as_array().unwrap();
            assert_eq!(statements.len(), 1, "{role}");
            assert_eq!(
                statements[0]["Principal"],
                serde_json::json!({"AWS": "arn:aws:iam::000000000000:user/teams/red/someone"}),
                "{role}"
            );
            assert_eq!(statements[0]["Effect"], "Allow", "{role}");
            assert_eq!(statements[0]["Action"], "sts:AssumeRole", "{role}");
        }
    }

    #[test]
    fn a_document_with_another_placeholder_or_that_is_no_object_is_refused() {
        let cases: [(&[u8], &str); 5] = [
            (
                br#"{"a":["x<region>"]}"#,
                "it holds a placeholder that nothing fills",
            ),
            (
                br#"{"<account-id>":1}"#,
                "it holds a placeholder that nothing fills",
            ),
            (
                br#"{"a":"<user-name"}"#,
                "it holds a placeholder that nothing fills",
            ),
            (b"[]", "it is not a JSON object"),
            (b"{", "it is not JSON"),
        ];
        for (file, why) in cases {
            assert_eq!(filled(file, &user("someone")).unwrap_err(), why);
        }
    }

    /// IAM lets a path hold a quote, a backslash and an angle bracket.
    #[test]
    fn a_users_path_cannot_change_a_documents_shape_or_pass_for_a_placeholder() {
        let name = r#"a","b":"\<x>/someone"#;
        let document = filled(br#"{"a":"u/<user-name>"}"#, &user(name)).unwrap();
        assert_eq!(document, serde_json::json!({"a": format!("u/{name}")}));
    }
}
