# typecast: assignment casting from text (queue 60, D1895)

What an attribute holds after `Item.new(qty: "12abc")`, for text that arrives as request parameters: integer, boolean,
float, decimal, date and time from strings, the value written to the database, `*_before_type_cast`,
`*_came_from_user?`, `read_attribute` against the reader. Loco's setters take typed values, so the step casts with
`loco_orm::cast` first (`Item::new().qty(cast::integer(s))`).

| step | covers |
|---|---|
| Y01 | integer: `"12abc"`, `" 12 "`, `"1e3"`, `""`, `"abc"`, `"1_000"`, the 4-byte range |
| Y02 | boolean: `0 f F false FALSE off OFF` are false, `""` is nil, `"no"` is true |
| Y03 | float |
| Y04 | decimal, rounded to the column scale |
| Y05 | date, invalid input is nil |
| Y06 | time, invalid input is nil, offsets applied |
| Y07 | before_type_cast and came_from_user? before and after a save |
| Y08 | `read_attribute` and the reader agree |
