---
title: Migrate templates to Tera 2 with an AI assistant
description: Where an AI converting Tera 1 templates to Tera 2 goes wrong — null handling, type tests, pat= patterns, default filters, and macros becoming components.
---

This document highlights the key considerations when migrating from Tera v1 to Tera v2 using AI tools.

Subtle issues exist such that a converted template may load successfully, but still contain errors
that only surface when it is rendered.


## Null Handling

In Tera v2, `<p>{{ text }}</p>` renders a blank tag if `text` is `null`.

If `text` is not in the context at all, or is a field its parent does not have, it is an error -- the worst kind of error, one that crashes only at runtime. A field of a `null` counts as missing too.

The solution is to convert access to anything that may be missing to `expr or ""` which renders fine.

This covers the last step of a path only. `post.author.name or ""` is still an error when `post` has no `author`: write `post.author?.name or ""`, see [below](#coalescing-operators).


## Detecting Types

In Tera v2, there are now `is array`, `is string` etc.

You no longer have to use `is iterable` and not knowing whether a value is a string or an array etc.


## Patterns Need `pat=`

In Tera v2, `is containing` requires `pat=` for the pattern.

Tera v1: `is containing("hello")`

Tera v2: `is containing(pat="hello")`


## Filters and Maps

In Tera v2, you can do `[item.key for item in collection if item.value != ""]`.

Tera v1's `map` and `filter` filters are gone: rewrite them as such an expression.


## Default Filter

In Tera v2, `result | default(value=42)` is no longer necessary.

Replace with `result or 42` which is much cleaner and detects if `result` is truthy or falsy.

There is one catch: if `result` is falsy, it will be replaced with the default after the `or`.

`result or ""` will be blank if `result == 0`, so beware of this behavior difference between Tera v1 and v2.


## Missing Filters

Many built-in filters from Tera v1 no longer load by default.

The `json_encode` filter is one of them. A map renders as something close to JSON, but not always valid JSON (a `null` in it renders as nothing), so in a Loco app use Loco's `to_json` filter: `{{ settings | to_json }}`.

Other old filters, such as `date` and `slugify`, are in the `tera-contrib` crate, each behind a Cargo feature. Add the crate to `Cargo.toml` and register the filter in `TeraView::build_with_post_process`.


## Coalescing Operators

Tera v2 has coalescing operators such as `foo?.bar?.baz` and `foo?[42]` etc.

Use them with `or`: `foo?.bar?.baz or "N/A"`.

You no longer need: `{% if not foo or not foo.bar or not foo.bar.baz %}N/A{% else %}{{ foo.bar.baz }}{% endif %}`

Tell the AI to replace such conditions with the coalescing operators.


## String Comparisons

Tera v2 now has built-in string comparisons, such as `>=`, `<` etc.

Your own custom filters in Tera v1 are no longer necessary.

If you have them, ask AI to convert them into the standard operators.


## Macros -> Components

Tera v2 has no macros: `{% macro .. %}` and `{% import .. %}` are errors. Ask the AI to convert the macros to components, and to remove all `import` statements.


## Use Components as Values

It is OK to use a Tera v2 component as value to a variable, just like Tera v1 macros.

Example: `{% set text = <foo bar={42} title="hello" /> %}`


## Component Gotcha's

### Naming

Previously, macros are scoped to the individual template file.

In Tera v2, components are globally-scoped.

Therefore, you can now use one name to render a component, instead of the file:macro
pair you needed in Tera v1.  The template file name no longer needs to be kept.

Suggested naming is to namespace the components, such as `foo.bar.baz`.

The AI can do the renaming, or it can be done via a global search-and-replace.


### Varargs

Tera v2 components, different from Tera v1 macros, accept a _fixed_ number of arguments.

Extra, unrecognized arguments will cause an error.

The solution is to put `...rest` at the end of the arguments list, and Tera v2 will put
all unrecognized arguments into that variable (commonly named `rest`) which is a map.

You can ask AI to only put `...rest` in components
where it detects additional arguments.


### Argument types

Tera v2 component arguments can be typed, and an argument with a value of the wrong type
will cause an error.

If a type is not specified, it is essentially `any`, which can be anything, `null` included. An argument with a type refuses `null`.

If a type is specified, e.g. `option: map`, then it expects an argument of that type.

There is no _union_ typing, so it is either `any` (type omitted) or a fixed type.

Notice that an argument without a default is _mandatory_, typed or not.


### Default arguments

Tera v2 optional component arguments can be given defaults.

However, the gotcha is that they are also _typed_.

Therefore, an argument `option = true` will type the argument `option` to `bool`, and it
will no longer accept anything other than a `bool`.

The only default that does not bind a type is `none`: `option = none` leaves the argument open to any value.


### Rendering components

You render a Tera v2 component this way: `{{ <component arg1=... arg2=... /> }}`. Without the `{{ }}` around it, the tag is plain text and goes to the browser as it is, with no error.

However, a gotcha is that all argument values, other than strings, _MUST BE WRAPPED_ in `{...}`.

For example: `{{ <component arg1="hello" arg2={42} arg3={ {"a":1, "b":2} } arg4={"hello" | upper} /> }}`

Notice that `arg1`'s value does not need to be wrapped in `{...}` because it is a string.

`arg2` is not a string, so it must be wrapped in `{...}`.

`arg3` is a map, and you must put _SPACES_ between the braces, otherwise Tera confuses them to
be `{{ ... }}` interpolations.  So `{ { map } }` for maps.

`arg4` looks like a string, but it is actually an expression with a filter, so it must also be wrapped.

Give the AI these rules. It may be best to start off by wrapping everything, including strings, e.g. `arg={"hello"}`,
and then to ask for a second pass that simplifies wrapped literal strings.

Check that every component call ends in `/>`.
