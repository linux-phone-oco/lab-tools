# image-set - the files one run made for one device

`image-set.json` is what crosses from what makes a device's images (`osfact`) to what puts them on it
(`image-install`), and the only thing that does: each file's name, format, size and sha256, the device they are for, and
the packages in them that may not be passed on. This crate is its types and its reader; `digest` is the sha256 both
sides take. It depends on neither side (`../image-install/tests/sides`) and has its own tag prefix (`image-set-v*`).

The format's JSON Schema is committed by its writer, `../osfact/schema/image-set.schema.json`
(`osfact schema --kind image-set`), and held to these types by osfact's `tests/schema.rs`. A reader refuses a version
it does not know, and a key it does not know.
