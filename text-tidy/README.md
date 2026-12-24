# text-tidy

Tracked text holds only stand-ins for hardware addresses, private network addresses, IPv6 addresses that say where
or which, and IMEI numbers. `text-tidy check` names file, line and kind, never the value; `text-tidy mask --map FILE`
puts the stand-ins in, the map staying outside the repository. A value known to be harmless is listed with its reason
in the repository's `text-tidy-allow.txt`. What it finds is `find` and `Value` in [`src/lib.rs`](src/lib.rs);
`text-tidy --help` lists the arguments.

## What it does not catch

A pass is not proof that a text holds nothing of the kind.

- Hardware addresses in groups of four with dots (`xxxx.xxxx.xxxx`), with spaces between the pairs, with octets of
  one digit, percent-encoded, or written without separators where no key or interface name says what they are.
- Hardware addresses inside longer runs of pairs: DHCPv6 identifiers (DUID), hex dumps.
- Public IPv4 addresses: they cannot be told from version numbers by their shape.
- IMEI numbers written in groups, with 16 digits (IMEISV), or glued to a word (`imei_...`).
- Names, network names, telephone numbers, serial numbers, IMSI, ICCID, e-mail addresses, coordinates. `check`
  knows none of them; `mask` replaces the names a person wrote into the map.

## Limits of `mask`

- At most 255 hardware addresses and 254 IPv4 addresses in one map; past that it stops with an error and writes
  nothing to the repository.
- A UTF-16 file is checked but not rewritten: mask it by hand.
- A file holding NUL bytes is named and left as it is.
- Two runs on one map at once may lose each other's entries.
