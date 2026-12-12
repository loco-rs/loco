// configurable_test.rb:57 an unnamed class's encrypted attribute is filtered as `catchphrase`, without a model prefix.
// Every model is a named struct: there are no unnamed classes, so every filter parameter has the model prefix.

fn probe() {
    loco_orm::encryption::unnamed_model_filter_parameter("catchphrase");
}

fn main() {}
// probe-expects: E0425
