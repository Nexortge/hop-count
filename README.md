# Hop Count

Hop Count finds the shortest chain of collaborations between two artists. A
collaboration is a feature, a production credit or membership of the same
band. Each step shows one track the two made together.

The data is a [Discogs data dump](https://data.discogs.com/): about 6.9
million artists and 7 million collaborations, held in memory as one network.
The search goes out from both artists at once, one step at a time, until the
two sides meet; that mostly takes under a millisecond. Of equally short
routes, the one with the most shared tracks is shown. Discogs is edited by its
users, so credits can be missing or wrong. Session musicians, writers, mixing
and samples do not count. Everything runs locally.

Built with Rust, Axum, SQLite, React, TypeScript, Tailwind CSS, Vite and
WebGL. Built by Nexortge.

## What you need

- [Rust](https://www.rust-lang.org/) (cargo)
- [Node.js](https://nodejs.org/) (npm)
- The Discogs dumps `discogs_<date>_artists.xml.gz`, `..._masters.xml.gz` and
  `..._releases.xml.gz` in the `data/` folder, plus their checksum file
  `discogs_<date>_CHECKSUM.txt`. They stay gzipped; the ingest streams them.
  If several months are present, the newest one is used.

## Once: build the web page

```sh
cd web && npm install && npm run build
```

## Read the dumps

```sh
cargo run --release -p ingest
```

This runs both phases and writes the result to `data/build/`:

- **phase A** checks the dumps against the checksum file, reads them and
  writes the raw credits to `data/build/raw.bin`, plus a count of every role
  name in `data/build/roles-track.tsv` and `roles-release.tsv`
  (`cargo run --release -p ingest -- read`). On the December 2026 dumps this
  takes about 8 minutes and writes a 14 GB `raw.bin`;
- **phase B** builds the network `data/build/network.bin` from them with
  the rules of the role table (`cargo run --release -p ingest -- build`).
  This way you can rebuild the network without reading the dumps again.
  On the December 2026 dumps this takes about 4 minutes and some 7 GB of
  memory; the heavy work is done here, so the server can stay light.
  Phase B also takes the artists from the artists dump: members are
  connected with their group, and aliases of one person (MF DOOM and
  Viktor Vaughn) become one artist. Aliases are merged only when both have
  the same real name in Discogs, or when one is named after the other's real
  name, and never with a group that has a member list.
  Left out: artists without a connection and without a release they made
  music on (credited only as a writer, designer, engineer and the like:
  3.3 million of the 10.2 million artists in the dump), compilations of
  Various Artists, unofficial releases (bootlegs,
  leaks), placeholder artists (Unknown Artist, No Artist, Traditional,
  Anonymous, and Various and Guests where they are credited on a track:
  they keep no connections, the real artists next to them do),
  and on a classical release a composer who is a main artist there
  but only composed it (Mozart next to the orchestra). Discogs often leaves
  out the "Composed By" credit there, so phase B first counts, per artist,
  the classical releases they composed and those they performed on (played,
  sang, conducted). Whoever composed at least 20 and more often than they
  performed counts as a composer on every classical release; the count is in
  `data/build/classical-composers.tsv`. Leonard Bernstein composed, but
  conducted more often, so he keeps his connections. The weight of a
  connection is the number of different tracks the two made together;
  versions of one track (same master and track title) count once.
  Phase B also picks the proof track of every connection and writes them
  to `data/build/proofs.sqlite`: the best-known track the two made together,
  that is the one whose master has the most releases (on a tie, the
  earliest). A track goes before a production credited for a whole album; a
  member who made no track with their group has the group as proof. Open
  the file with any SQLite tool: one row per pair of artists, by Discogs id
  (`a` is the lower id), with title, credits, album, year, kind, the aliases
  they were credited under, the number of other tracks, and the master and
  release. The credits are JSON, a line per role as the page shows them
  under the title: the main artists, then `Featuring`, `Produced by` and
  `Co-produced by`, by the names printed on the record. Mixing, mastering
  and other roles that make no connection are not in them.

At the end phase B prints a summary: the number of artists, the connections
per kind, how much memory the network takes in the server, and the size of
`network.bin` and `proofs.sqlite`. On the December 2026 dumps:

```text
Phase B done in 4m01s: 6901970 artists, 7052852 connections (2579109 feature, 2065743 production, 2408000 member), plus 1838942 only on tracks with more than three artists (not used for paths)
In the server's memory: 531.7 MB (152.1 MB connections, 379.6 MB artists and their names)
data/build/network.bin: 475.8 MB
data/build/proofs.sqlite: 738.2 MB
```

Pick other folders with `--dumps` and `--build`, and another role table with
`--roles`.

## The role table

[`role-table.txt`](role-table.txt) says which Discogs credits count as a
connection, in plain text: no Rust needed. Each line is a kind and a name:

```text
[roles]
feature     featuring          # a guest artist on the track
feature     [featuring]        # any role with this addition, such as "Vocals [Featuring]"
production  producer
discard     producer [executive]
performing  violin             # no connection, but keeps a composer who plays connected

[joins]
guest       feat               # "Shazz Feat. Derek Bays": Derek Bays is a guest
main        &                  # "A & B": two main artists
discard     remixed by         # "A Remixed By B": B is not an artist of the track
```

The comments at the top of the file explain the kinds and the rules. After
a change, run only phase B. It also writes what the table doesn't know yet,
by count: `data/build/unclassified-roles.tsv` (these roles count as discard)
and `data/build/unclassified-joins.tsv` (these joins count as main).

`cargo run --release -p ingest -- survey` writes `data/build/survey.md`: a
report on `raw.bin` with counts and examples of how Discogs credits features,
composers on classical releases, unofficial releases and aliases, and the most
common roles, plus the full count by base role (lower case, without the
addition in brackets) in `data/build/roles-track-base.tsv` and
`roles-release-base.tsv`. It takes about a minute and a half.

## Photos and covers (optional)

The dumps have no pictures, so the server asks the Discogs API for the photos
of the artists in a path and the covers of their proof tracks. For that it
needs a personal access token:

1. Sign in on [discogs.com](https://www.discogs.com/) and open
   [Settings → Developers](https://www.discogs.com/settings/developers).
2. Click **Generate new token** and copy the token.
3. Copy `.env.example` to `.env` in the root of the repo and put the token
   after `DISCOGS_TOKEN=`.

The token stays on the server: `.env` is in `.gitignore`, and the browser only
gets the pictures, never the token. Instead of a token, the consumer key and
secret of a Discogs app work too (`DISCOGS_CONSUMER_KEY` and
`DISCOGS_CONSUMER_SECRET`). Without either, the page shows initials and empty
records.

Each picture is asked for once and then kept in `data/images/` (`--images` for
another folder), and so is the answer that there is none: delete a file there
to ask again. The server keeps to the API's limit of 60 requests a minute and
says who it is with its own User-Agent (`HopCount/<version>`). When Discogs
can't be reached or says to slow down, nothing is kept and the next view asks
again. The path shows right away with initials and empty records; the
pictures fade in as they come.

## Start the server

```sh
cargo run --release -p server
```

Then open <http://localhost:3000>. The server loads `data/build/network.bin`
into memory, looks up the proof tracks of a path in
`data/build/proofs.sqlite`, and serves the web page from `web/dist/`.
The network is kept in flat arrays, without an allocation per artist or a
hash table: artists are numbered in the order of their Discogs id, so one is
found by id with a binary search. It is read straight from the file, so
starting takes no more memory than running. On the December 2026 dumps the
server starts in about 1.5 seconds and takes about 530 MB of memory, 150 MB
of it for the connections. See `--help` for other folders or
another port.

Finding an artist (`/api/artists?q=`) looks at every name an artist goes by:
the name shown, aliases and name variations. Case, accents and punctuation
don't matter ("beyonce" finds Beyoncé, "jay z" Jay-Z), and neither do one
typo in three to five letters or two from six ("Kendrik Lamar"). Exact
names and names that start with what was typed go first, the best known
first: the most releases, where an exact name counts ten times its releases
("the" finds The Beatles, "air" finds AIR before Air Supply). Then names
with typos. A match on a name variation counts a tenth of the releases
(Discogs makes a variation of every way an artist was credited, mistakes
included: "Drake" finds Drake before Pete Drake). Under three letters only
the exact name counts ("U2"), and name variations only from four.
Placeholders such as Anonymous can't be found. At most ten artists come
back, each with a detail to tell namesakes apart: the number of releases
they made music on (as main artist, or with a role that is not discarded:
writers don't count), the first and last year of those (that of the
master, so a reissue counts as the original), and the artist they made the
most tracks with. The names are an FST in `network.bin`, searched with a
Levenshtein automaton.

A path is the fewest hops between two artists; of all paths that short, the
strongest wins: the highest sum of tracks made together over its hops. The
search goes breadth-first from both artists at once, a whole layer at a time,
on the side with the smaller layer. There is no maximum number of hops. Besides
the path, the answer gives the number of connections the search looked at
(`checked`, each about once) and the names of up to twelve of the
best-connected artists it reached (`visited`, each name once), for the search
animation. On the real network (December dump) a search takes about half a
millisecond; of 500 searches between random artists the slowest took 6 ms.

## Development

- Tests: `cargo test` (backend), and `npm test` and `npm run typecheck` in
  `web/`.
- Search speed on a big made-up network (2 million artists, 8 million
  connections): `cargo test --release -p graph --test speed -- --ignored --nocapture`.
- The web page with hot reload: start the server, then `npm run dev` in
  `web/`; API requests are proxied to port 3000.
- The backend tests run on a **mini Discogs**: small, hand-written dumps in the
  real Discogs format in `fixtures/mini-discogs/`. The tests gzip them like the
  real dumps, run them through the whole ingest and then query the API.
- The web page tests (Vitest and React Testing Library) render the page
  against a fake API with fixed answers (`web/src/App.test.tsx`).
- The picture tests (`crates/server/tests/images.rs`) run a fake Discogs API
  on a local port and count what the server asks it.
- The look follows the design canvas "Hop Count": its tokens (colors,
  spacing, radii, text styles) are the Tailwind theme in `web/src/index.css`,
  and its components are in `web/src/components/`. The fonts are Archivo
  Black and Geist, served from the page itself (no font CDN).
- The logo is a spinning record in plain WebGL, without a 3D library
  (`web/src/components/record-gl.ts`). It draws only while it moves and is in
  view; without WebGL, or when the browser takes WebGL away, the flat SVG
  record (`RecordLogo`) shows instead. jsdom has no WebGL, so the page tests
  see the flat record; `Record.test.tsx` replaces the WebGL part with a fake.

## Layout

| Folder           | What                                                           |
| ---------------- | -------------------------------------------------------------- |
| `crates/ingest`  | Reads the dumps (phase A) and builds the network (phase B)     |
| `crates/graph`   | Network core: file format, loading, path search, name search   |
| `crates/server`  | Local web server (Axum): the API and the built web page        |
| `web`            | Web page: Vite + React + TypeScript + Tailwind                 |

Glossary: [`CONTEXT.md`](CONTEXT.md). Decisions: [`docs/adr/`](docs/adr/).

Data from [Discogs](https://www.discogs.com/).
