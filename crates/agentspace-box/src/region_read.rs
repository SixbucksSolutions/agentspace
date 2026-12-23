//! `status -All`'s three reads of one region's hosts (operator.md, Every host at once: -All, "What
//! `status -All` reads of a region"; Calls by command, the `status -All` row; D191 I1 to I3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Each function makes **one call about every ID it is given**, in the order given and joined by
//! commas in one filter, and **no call at all for no IDs**. Each returns the answer's elements by
//! their own ID, so that a caller matches a host with its element by ID and never by position: an
//! answer keeps no order, and MAY hold fewer elements than the IDs asked about, or more. The first
//! element with an ID is that ID's; one with no string ID is ignored. What a host's element holds,
//! and what a missing one means, are the caller's.
//!
//! A failed call returns its [`Failure`], #0034's sign-in message included, as every call of this
//! crate does. Every ID MUST be of a host in `region`, since the call is made there (D183 R2).

use std::collections::BTreeMap;

use agentspace_operator_api::{Aws, Call, Failure, Output};
use serde_json::Value;

use crate::answer::{INSTANCE_INFORMATION_LIST, PING_STATUS, STATE_NAME, unexpected};

/// An answer's elements, each under its own ID.
pub type ById = BTreeMap<String, Value>;

/// One `ec2 describe-instances --filters Name=instance-id,Values=<id>,<id>,...` (JSON): every
/// element of `Reservations[].Instances[]`, by its `InstanceId`. A filter leaves out an instance EC2
/// does not know, where `--instance-ids` fails the whole call for it. **An answer with no
/// `Reservations` array MUST NOT read as an empty one**, which would say that no instance exists: it
/// is the failure `agentspace: Unexpected answer from ec2 describe-instances: no
/// Reservations[0].Instances[0].State.Name.`, as for one instance's answer (FB-08).
pub fn instances_by_id(aws: &dyn Aws, region: &str, ids: &[&str]) -> Result<ById, Failure> {
    let Some(answer) = ask(
        aws,
        region,
        "ec2",
        "describe-instances",
        "Name=instance-id",
        ids,
    )?
    else {
        return Ok(ById::new());
    };
    let instances = answer
        .pointer("/Reservations")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected("ec2 describe-instances", STATE_NAME))?
        .iter()
        .flat_map(|reservation| elements(reservation, "/Instances"));
    Ok(by_id(instances, "InstanceId"))
}

/// One `ec2 describe-volumes --filters Name=volume-id,Values=<vol>,<vol>,...` (JSON): every element
/// of `Volumes[]`, by its `VolumeId`. An answer with no `Volumes` holds no element.
pub fn volumes_by_id(aws: &dyn Aws, region: &str, ids: &[&str]) -> Result<ById, Failure> {
    let answer = ask(
        aws,
        region,
        "ec2",
        "describe-volumes",
        "Name=volume-id",
        ids,
    )?;
    Ok(answer.map_or_else(ById::new, |answer| {
        by_id(elements(&answer, "/Volumes"), "VolumeId")
    }))
}

/// One `ssm describe-instance-information --filters Key=InstanceIds,Values=<id>,<id>,...` (JSON):
/// every element of `InstanceInformationList[]`, by its `InstanceId`. **An instance in no element
/// is one Session Manager does not know yet, so an answer with no list MUST NOT read as an empty
/// one**: it is the failure `agentspace: Unexpected answer from ssm describe-instance-information:
/// no InstanceInformationList[0].PingStatus.`, as for one instance's answer (FB-08).
pub fn instance_information_by_id(
    aws: &dyn Aws,
    region: &str,
    ids: &[&str],
) -> Result<ById, Failure> {
    let Some(answer) = ask(
        aws,
        region,
        "ssm",
        "describe-instance-information",
        "Key=InstanceIds",
        ids,
    )?
    else {
        return Ok(ById::new());
    };
    let list = answer
        .pointer(INSTANCE_INFORMATION_LIST)
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected("ssm describe-instance-information", PING_STATUS))?;
    Ok(by_id(list, "InstanceId"))
}

/// One call with the one filter `<filter>,Values=<id>,<id>,...`, or `None`, and no call, for no IDs.
fn ask(
    aws: &dyn Aws,
    region: &str,
    service: &str,
    operation: &str,
    filter: &str,
    ids: &[&str],
) -> Result<Option<Value>, Failure> {
    if ids.is_empty() {
        return Ok(None);
    }
    let filter = format!("{filter},Values={}", ids.join(","));
    let answer = aws.call(&Call {
        region,
        service,
        operation,
        args: &["--filters", &filter],
        output: Output::Json,
    })?;
    Ok(Some(answer))
}

/// The array at `pointer`, or no element when it is missing or no array.
fn elements<'v>(value: &'v Value, pointer: &str) -> &'v [Value] {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The elements by their `member`, the first with each ID kept.
fn by_id<'v>(elements: impl IntoIterator<Item = &'v Value>, member: &str) -> ById {
    let mut found = ById::new();
    for element in elements {
        if let Some(id) = element.get(member).and_then(Value::as_str) {
            found
                .entry(id.to_string())
                .or_insert_with(|| element.clone());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_operator_api::{AwsError, CallerFailure, DEFAULT_REGION, SIGN_IN_MESSAGE};
    use serde_json::json;
    use std::cell::RefCell;

    const A: &str = "i-11111111111111111";
    const B: &str = "i-22222222222222222";
    const C: &str = "i-33333333333333333";
    const OTHER_REGION: &str = "us-east-1";

    type Read = fn(&dyn Aws, &str, &[&str]) -> Result<ById, Failure>;

    /// An AWS that records each call and answers one canned result.
    struct Recorder {
        calls: RefCell<Vec<(String, String, Output)>>,
        answer: Result<Value, AwsError>,
    }

    impl Recorder {
        fn new(answer: Result<Value, AwsError>) -> Self {
            Recorder {
                calls: RefCell::default(),
                answer,
            }
        }
    }

    impl Aws for Recorder {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            let mut line = vec![call.service, call.operation];
            line.extend(call.args);
            self.calls
                .borrow_mut()
                .push((call.region.to_string(), line.join(" "), call.output));
            self.answer.clone()
        }
    }

    /// An answer that holds these elements.
    type Holding = fn(Vec<Value>) -> Value;

    /// Each read, the call it makes up to its IDs, its elements' ID member, and its answer.
    fn reads() -> [(Read, &'static str, &'static str, Holding); 3] {
        [
            (
                instances_by_id,
                "ec2 describe-instances --filters Name=instance-id,Values=",
                "InstanceId",
                |elements| json!({"Reservations": [{"Instances": elements}]}),
            ),
            (
                volumes_by_id,
                "ec2 describe-volumes --filters Name=volume-id,Values=",
                "VolumeId",
                |elements| json!({"Volumes": elements}),
            ),
            (
                instance_information_by_id,
                "ssm describe-instance-information --filters Key=InstanceIds,Values=",
                "InstanceId",
                |elements| json!({"InstanceInformationList": elements}),
            ),
        ]
    }

    #[test]
    fn each_read_is_one_json_call_in_its_region_naming_every_id_in_the_order_given() {
        for (read, call, _, answer) in reads() {
            for (ids, values) in [
                (vec![A], A.to_string()),
                (vec![C, A, B], format!("{C},{A},{B}")),
            ] {
                let aws = Recorder::new(Ok(answer(vec![])));
                assert_eq!(read(&aws, OTHER_REGION, &ids).unwrap(), ById::new());
                assert_eq!(
                    *aws.calls.borrow(),
                    [(
                        OTHER_REGION.to_string(),
                        format!("{call}{values}"),
                        Output::Json
                    )]
                );
            }
        }
    }

    #[test]
    fn no_ids_make_no_call() {
        for (read, call, _, _) in reads() {
            let aws = Recorder::new(Err(AwsError::Failed("must not be called".to_string())));
            assert_eq!(read(&aws, DEFAULT_REGION, &[]).unwrap(), ById::new());
            assert!(aws.calls.borrow().is_empty(), "{call}");
        }
    }

    #[test]
    fn elements_are_kept_by_their_own_id_whatever_the_order_the_first_one_of_an_id_winning() {
        for (read, call, member, answer) in reads() {
            let element = |id: Value, n: i64| json!({member: id, "N": n});
            let aws = Recorder::new(Ok(answer(vec![
                json!({"N": 1}),
                element(json!(5), 2),
                element(json!(B), 3),
                element(json!(A), 4),
                element(json!(B), 5),
                json!("no object"),
            ])));
            let found = read(&aws, DEFAULT_REGION, &[A, B, C]).unwrap();
            let numbers: Vec<_> = found
                .iter()
                .map(|(id, element)| (id.as_str(), element["N"].as_i64().unwrap()))
                .collect();
            assert_eq!(numbers, [(A, 4), (B, 3)], "{call}");
        }
    }

    #[test]
    fn instances_are_looked_for_in_every_reservation() {
        let aws = Recorder::new(Ok(json!({"Reservations": [
            {"Instances": [{"InstanceId": C}, {"InstanceId": B}]},
            {},
            {"Instances": "no list"},
            {"Instances": [{"InstanceId": A}]},
        ]})));
        let found = instances_by_id(&aws, DEFAULT_REGION, &[A, B, C]).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), [A, B, C]);
    }

    #[test]
    fn an_answer_with_no_list_fails_but_for_volumes_where_it_holds_no_element() {
        for answer in [
            json!({}),
            json!(null),
            json!({"Reservations": 1, "Volumes": 1, "InstanceInformationList": 1}),
        ] {
            let aws = Recorder::new(Ok(answer));
            assert_eq!(
                volumes_by_id(&aws, DEFAULT_REGION, &[A]).unwrap(),
                ById::new()
            );
            for (read, message) in [
                (
                    instances_by_id as Read,
                    "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].State.Name.",
                ),
                (
                    instance_information_by_id,
                    "agentspace: Unexpected answer from ssm describe-instance-information: no InstanceInformationList[0].PingStatus.",
                ),
            ] {
                assert_eq!(
                    read(&aws, DEFAULT_REGION, &[A]).unwrap_err(),
                    Failure {
                        message: message.to_string(),
                        caller: CallerFailure::CouldNotReach,
                    }
                );
            }
        }
    }

    #[test]
    fn a_failed_call_is_its_failure_the_sign_in_message_included() {
        for (read, call, _, _) in reads() {
            let aws = Recorder::new(Err(AwsError::Failed("the call failed".to_string())));
            assert_eq!(
                read(&aws, DEFAULT_REGION, &[A]).unwrap_err().message,
                "agentspace: the call failed",
                "{call}"
            );
            let aws = Recorder::new(Err(AwsError::SignIn));
            assert_eq!(
                read(&aws, DEFAULT_REGION, &[A]).unwrap_err().message,
                SIGN_IN_MESSAGE,
                "{call}"
            );
        }
    }
}
