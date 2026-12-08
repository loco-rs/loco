## 143. Serialized documents: `serialize :content, type: Hash` (AT, D254)

Rails' `serialize :content, type: Hash` reads a NULL column as `{}`, not as `nil`. `Json<T>` reads NULL as `None`;
`Serialized<T>` is the document type whose NULL reads as `T::default()`. Declare the column `Option<..>` (it is
nullable in the table); a row that is read is always `Some`.

```rust,ignore
pub type Hash = BTreeMap<String, String>;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub settings: Option<Serialized<Hash>>,           // serialize :settings, type: Hash
    pub tags: Option<Serialized<Vec<String>>>,        // serialize :tags, type: Array
    pub blob: Option<SerializedBlob<Vec<String>>>,    // serialize :blob, type: Array, on a binary column
    pub plain: Option<Json<Hash>>,                    // not serialized: NULL stays None
}

let topic = Topic::new().create(&db).await?;          // every column is NULL in the table
assert_eq!(topic.settings, Some(Serialized(Hash::new())));
assert_eq!(topic.tags, Some(Serialized(Vec::new())));
assert_eq!(topic.blob, Some(SerializedBlob(Vec::new())));
assert_eq!(topic.plain, None);
```

The JSON text `null` an old writer stored and an empty blob read the same way. Only absence defaults: a document of
another type is `Error::Decode`, and so is a blob that is not JSON.

The write side is `Json<T>`'s. A document is written as the document, `None` as NULL, and the empty document as the
text `{}`, so `where(settings: nil)` finds the NULL rows only (Rails also writes `{}` as NULL; loco-orm does not).

```rust,ignore
let topic = Topic::new().settings(Serialized(hash(&[("color", "blue")]))).create(&db).await?;
let cleared = topic.change().settings(None::<Serialized<Hash>>).update(&db).await?;
assert_eq!(cleared.settings, Some(Serialized(Hash::new())));       // NULL in the table, `{}` when read
let nulls = Topic::query().filter(Topic::settings.is_null()).all(&db).await?;
```

A record that reads NULL as `Some(default)` compares that value, not the NULL, so assigning `None` to it is a change;
keep a column on `Json<T>` when that must stay unchanged. The document type needs `Default`; one without does not
compile.
