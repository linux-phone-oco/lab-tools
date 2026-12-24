# text-tidy

Tracked text holds only stand-ins for hardware addresses, private and public IPv4 addresses, IPv6 addresses that say
where or which, IMEI numbers and serial numbers. A tool that keeps captured text calls `map::locked` and
`StandIns::mask`; `default-features = false` leaves the command line and the exception list's reader out (`allow`
brings the reader back).

    text-tidy check [--repo FOLDER] [--map FILE]
    text-tidy mask --map FILE [--new-map] [--repo FOLDER]

`check` names file, line and kind, never the value. With the lab machine's map (`--map` or `TEXT_TIDY_MAP`) it also
refuses the names written there; where no map is, as in CI, names are not checked. Exit 0: nothing left; 1: something
is; 2: it could not be done.

`mask` puts the stand-ins in. The same value gets the same stand-in while one map is used; the map is the key back,
mode 600, refused inside any git work tree, read and written under a lock. A map is started only by `--new-map`. What
it cannot rewrite (a UTF-16 file, a file holding NUL bytes, a link, a file's name) it names, and ends 1.

## Exceptions

`text-tidy-allow.txt` at the repository's root, a line each, never a value:

    KIND COUNT PATH  # reason

Exactly COUNT values of that kind in that file pass; one more or one fewer fails. `mask` leaves them, and fails
rather than guess when the count is off. KIND is the word `check` prints.

A count says how many values stand there, not which: one excused value swapped for another keeps the count. Read the
file again when it changes.

A serial number that is public and already declared in the repository is named by where it stands, never written
again:

    public serial FILE KEY  # reason

for example `public serial device.toml fastboot.serial`. **This publishes the value**: every file of the repository
may hold it from then on, and the history keeps it after the line is gone. Only the repository's owner decides this.
The reason names who decided it. Only a serial can be declared so. `check` and `mask` read it from that TOML file, which git must track, pass it in every
file and never mask it; `check` says each declaration at every run; a file or key that is not there ends 2. A tool
that masks text itself takes the same from `allow::load(root)?.public`.

## What it takes as harmless

The documentation ranges (RFC 7042, 5737, 3849), the benchmarking range (RFC 2544), the stand-ins, QEMU's and
multicast hardware addresses, the lab's USB network (172.16.40.0 to 172.16.49.255) and the addresses spelling it,
addresses software fixes, well-known public resolvers, placeholder serials.

## What it does not catch

A pass is not proof that a text holds nothing of the kind.

- Not looked for at all: IMSI, ICCID, IMEISV, IMEI written in groups, telephone numbers, network names (SSID), e-mail
  addresses, coordinates. Host and network names only as far as a person wrote them into the map.
- Serial numbers that no key names (`adb -s SERIAL`, a `/dev/disk/by-id` path), or with no digit. `check` does not
  see them; `mask` replaces one the map already knows from a place that named it.
- A real address that happens to lie in the stand-ins' own range (`02:00:5e:53:..`) passes: for a random address
  that is about one in a billion.
- Hardware addresses: written without separators where no key or interface name says what they are; with spaces
  and no naming word within a few words before; in dotted groups or with `-` or `_` when they hold digits only
  (dotted: no letter); inside longer runs of pairs (DHCPv6 identifiers, hex dumps).
- IPv4: four numbers right after `version`, `firmware`, `release`, `build` or `v` are taken for a version; a public
  address with a leading zero too. A version that stands alone and reads as a private or public address is refused
  and needs an exception.
- IMEI: only 15 digits that begin with a reporting body's two digits, and not before `ns`, `us` or `ms`.
- Compressed or encoded content.

## Limits

- A UTF-16 file is checked but not rewritten.
- A run of `mask` that stops between files leaves some masked; run it again.
