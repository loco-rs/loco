// The async test bodies nest deeply enough to pass the default limit.
#![recursion_limit = "256"]

mod jobs;
mod models;
mod requests;
mod tasks;
