use super::*;

#[test]
fn savestate_records_split_at_each_record_end() {
    let n = Node {
        index: 0,
        kind: NodeKind::Object,
        name: "savestate".to_string(),
        args: Vec::new(),
        body: ["1", "2", ";", ";", "foo", "4", ";"]
            .map(String::from)
            .to_vec(),
    };
    assert_eq!(
        records(&n),
        vec![
            vec!["1".to_string(), "2".to_string()],
            Vec::new(),
            vec!["foo".to_string(), "4".to_string()],
        ]
    );
}
