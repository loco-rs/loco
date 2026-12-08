#[test]
fn ui() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/attributes_serialized_attribute__*.rs");
}
