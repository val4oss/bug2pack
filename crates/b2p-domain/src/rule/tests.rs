use jiff::Timestamp;

use super::*;
use crate::{Bug, BugId, NeedinfoRequest, Openness, Package, Status, Tag};

fn rule(s: &str) -> Rule {
    s.parse().unwrap()
}

fn err(s: &str) -> RuleError {
    s.parse::<Rule>().unwrap_err()
}

fn bug() -> Bug {
    let mut b = Bug::new(
        BugId::Bugzilla(1234),
        "VUL-0: CVE-2024-1234: curl: overflow",
        Status::new("IN_PROGRESS", Openness::Open),
    );
    b.priority = Some("P2 - High".into());
    b.assignee = Some("Jane@example.com".into());
    b.cves = vec!["CVE-2024-1234".parse().unwrap()];
    b.needinfo = vec![NeedinfoRequest {
        requestee: "bob@example.com".into(),
        requester: "jane@example.com".into(),
        date: Timestamp::UNIX_EPOCH,
    }];
    b
}

fn eval(r: &str, bug: &Bug) -> bool {
    let tags = [Tag::new(bug.id.clone(), "Urgent").unwrap()];
    let packages = ["curl".parse::<Package>().unwrap()];
    rule(r).evaluate(&Candidate {
        bug,
        tags: &tags,
        packages: &packages,
    })
}

#[test]
fn tdd_example_parses_and_evaluates() {
    let r = r#"summary ~ "^VUL-0: CVE" and open"#;
    let mut b = bug();
    assert!(eval(r, &b));
    b.status = Status::new("RESOLVED", Openness::Closed);
    assert!(!eval(r, &b));
}

#[test]
fn comparisons_ignore_case_and_handle_missing_fields() {
    let b = bug();
    assert!(eval(r#"status = "in_progress""#, &b));
    assert!(eval(r#"assignee = "jane@EXAMPLE.com""#, &b));
    assert!(!eval(r#"severity = "Major""#, &b));
    assert!(eval(r#"severity != "Major""#, &b));
    assert!(!eval(r#"severity ~ ".""#, &b));
    assert!(eval(r#"priority ~ "^P2""#, &b));
    assert!(eval(r#"priority ~ "(?i)^p2""#, &b));
}

#[test]
fn id_is_compared_in_canonical_form() {
    let b = bug();
    assert!(eval(r#"id = "boo#1234""#, &b));
    assert!(eval(r#"id = "1234""#, &b));
    assert!(eval(r#"id != "bsc#1""#, &b));
    assert!(eval(r#"id ~ "^bsc#12""#, &b));
}

#[test]
fn has_tests_tags_packages_cves_and_needinfo() {
    let b = bug();
    assert!(eval(r#"tag has "urgent""#, &b));
    assert!(eval(r#"tag has "URGENT""#, &b));
    assert!(!eval(r#"tag has "later""#, &b));
    assert!(eval(r#"package has "curl""#, &b));
    assert!(eval(r#"cve has "cve-2024-1234""#, &b));
    assert!(!eval(r#"cve has "CVE-2024-9999""#, &b));
    assert!(eval(r#"needinfo has "Bob@example.com""#, &b));
}

#[test]
fn operators_have_the_usual_precedence() {
    let b = bug();
    // and binds tighter than or: true or (false and false)
    assert!(eval("open or closed and closed", &b));
    // with parentheses: (true or false) and false
    assert!(!eval("(open or closed) and closed", &b));
    assert!(eval("not closed", &b));
    assert!(eval("not not open", &b));
    assert!(eval("OPEN AND NOT CLOSED", &b));
}

#[test]
fn syntax_errors_say_where_and_what_was_expected() {
    let e = err("open and");
    assert_eq!(e.column(), 9);
    assert_eq!(
        e.to_string(),
        "at column 9: expected a condition (a field name, `open`, \
         `closed`, `not` or `(`), found the end of the rule"
    );
    assert_eq!(
        err("summary open").message(),
        "expected `=`, `!=` or `~` after `summary`, found `open`"
    );
    assert_eq!(err("summary ~ =").message(), "expected a value, found `=`");
    assert_eq!(
        err("tag foo").message(),
        "expected `=`, `!=`, `~=` or `has` after `tag`, found `foo`"
    );
    assert_eq!(
        err("(open").message(),
        "expected `)`, found the end of the rule"
    );
    assert_eq!(err("open closed").column(), 6);
    assert!(err("colour = \"red\"").message().contains("unknown field"));
    assert_eq!(err("").column(), 1);
}

#[test]
fn invalid_values_are_rejected_at_parse_time() {
    assert!(
        err(r#"summary ~ "(""#)
            .message()
            .starts_with("invalid regular")
    );
    assert_eq!(err(r#"id = "nope""#).column(), 6);
    assert!(err(r#"cve has "CVE-24""#).message().contains("invalid CVE"));
    assert!(
        err(r#"package has "a b""#)
            .message()
            .contains("invalid Package")
    );
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let deep = format!("{}open{}", "(".repeat(1000), ")".repeat(1000));
    assert!(err(&deep).message().contains("nested deeper"));
    let nots = format!("{}open", "not ".repeat(1000));
    assert!(err(&nots).message().contains("nested deeper"));
    assert!(
        rule(&format!("{}open{}", "(".repeat(30), ")".repeat(30))).evaluate(
            &Candidate {
                bug: &bug(),
                tags: &[],
                packages: &[]
            }
        )
    );
}

#[test]
fn long_flat_rules_are_fine() {
    let long = vec!["open"; 20_000].join(" and ");
    assert!(rule(&long).evaluate(&Candidate {
        bug: &bug(),
        tags: &[],
        packages: &[]
    }));
}

#[test]
fn patterns_compare_by_source() {
    assert_eq!(rule(r#"summary ~ "a+""#), rule(r#"summary ~ "a+""#));
    assert_ne!(rule(r#"summary ~ "a+""#), rule(r#"summary ~ "b+""#));
}

#[test]
fn tilde_equals_operator_and_ampersand_pipe() {
    let b = bug();
    assert!(eval(r#"summary ~= "^VUL" & open"#, &b));
    assert!(eval(r#"summary ~= "^VUL" && open"#, &b));
    assert!(eval(r#"status = "RESOLVED" | open"#, &b));
    assert!(eval(r#"status = "RESOLVED" || open"#, &b));
}

#[test]
fn wildcards_star_and_question_mark() {
    let b = bug();
    assert!(eval(r#"summary ~= "curl*""#, &b));
    assert!(eval(r#"summary ~= "*overflow""#, &b));
    assert!(eval(r#"summary ~= "c?rl*""#, &b));
    assert!(!eval(r#"summary ~= "wget*""#, &b));
}

#[test]
fn field_aliases_and_set_operators() {
    let b = bug();
    assert!(eval(r#"tags = "urgent""#, &b));
    assert!(eval(r#"tags != "cve""#, &b));
    assert!(eval(r#"tags ~= "urg*""#, &b));
    assert!(eval(r#"packages = "curl""#, &b));
    assert!(eval(r#"packages ~= "cu*""#, &b));
    assert!(eval(r#"cves = "CVE-2024-1234""#, &b));
    assert!(!eval(r#"packages = "wget""#, &b));
}

#[test]
fn deadline_field_and_dateline_alias() {
    use jiff::civil::Date;
    let mut b = bug();
    b.deadline = Some(Date::constant(2024, 4, 15));
    assert!(eval(r#"deadline = "2024-04-15""#, &b));
    assert!(eval(r#"dateline = "2024-04-15""#, &b));
    assert!(eval(r#"deadline ~= "2024*""#, &b));
    assert!(!eval(r#"deadline = "2025-01-01""#, &b));
}

#[test]
fn unquoted_values_parse() {
    let b = bug();
    assert!(eval("summary ~= ^VUL* & open", &b));
    assert!(eval("tags = urgent", &b));
    assert!(eval("packages = curl", &b));
}

#[test]
fn set_field_empty_and_not_empty() {
    let mut b = bug();
    assert!(eval(r#"cve != "" & open"#, &b));
    assert!(eval(r#"cve != """#, &b));
    assert!(!eval(r#"cve = """#, &b));

    b.cves.clear();
    assert!(!eval(r#"cve != """#, &b));
    assert!(eval(r#"cve = """#, &b));
    assert!(!eval(r#"cve != "" & open"#, &b));

    assert!(eval(r#"tags != """#, &b));
    assert!(!eval(r#"tags = """#, &b));
    assert!(eval(r#"packages != """#, &b));
    assert!(!eval(r#"packages = """#, &b));
    assert!(eval(r#"needinfo != """#, &b));
    assert!(!eval(r#"needinfo = """#, &b));
}
