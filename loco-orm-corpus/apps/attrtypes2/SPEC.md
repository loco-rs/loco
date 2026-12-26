# attrtypes2 (D2803)

The built-in attribute types Rails names, over one table `things` (`price` decimal(5,2), `flag` boolean, `born` date, `cfg` text). Ruby declares `attribute :price, :decimal, precision: 5, scale: 2`, `:boolean`, `:date`, `:json`;
Loco `Attr<DecimalAttr<5, 2>>`, `Attr<BooleanAttr>`, `Attr<DateAttr>`, `Attr<JsonAttr>`.

| step | covers |
|---|---|
| B01 | decimal: integer, text, float, exponent, `abc`, blank, nil, a long decimal, `1,5`, `1_000.5` Cov: S.dec.precision, S.str.empty_ws, S.null.heavy |
| B02 | a decimal saved and read; the stored value Cov: S.dec.precision |
| B03 | `where` with text, a decimal, a long decimal, nil Cov: S.dec.precision, S.null.in_predicate |
| B04 | boolean: every spelling Cov: S.bool.repr |
| B05 | a boolean saved, `where` with text, dirty Cov: S.bool.repr |
| B06 | date from text forms, a time, nil Cov: S.time.range, S.null.heavy |
| B07 | a date saved and read; dirty tracking Cov: S.time.range |
| B08 | json: what each input becomes and what the column stores Cov: S.json.null, S.json.structure |
| B09 | json saved and read; text that is not JSON reads as nil Cov: S.json.null |
| B10 | json dirty tracking: key order, array order, a changed copy Cov: S.json.structure |
| B11 | defaults go through the type; a new record lists them as changes Cov: S.col.db_default |
| B12 | one update with text for every attribute |

Intentional differences: Rails' `:date` returns an assigned Integer unchanged (`born = 20260304`); a typed `Date` cannot, so no step assigns one. In-place mutation of a loaded JSON value is a changed copy.
