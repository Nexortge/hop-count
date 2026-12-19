# Hop Count

Hop Count vindt de kortste keten van echte samenwerkingen tussen twee
muziekartiesten (feature, productie of bandlid), met bij elke stap het nummer
dat het bewijst. De data komt uit de maandelijkse
[Discogs-dumps](https://data.discogs.com/). Alles draait lokaal.

## Wat je nodig hebt

- [Rust](https://www.rust-lang.org/) (cargo)
- [Node.js](https://nodejs.org/) (npm)
- De Discogs-dumps `discogs_<datum>_artists.xml.gz`, `..._masters.xml.gz` en
  `..._releases.xml.gz` in de map `data/`. Ze blijven gezipt; de ingest leest
  ze als stroom. Staan er meerdere maanden, dan wordt de nieuwste gebruikt.

## Eenmalig: de webpagina bouwen

```sh
cd web && npm install && npm run build
```

## De dumps inlezen

```sh
cargo run --release -p ingest
```

Dit draait beide fasen en schrijft het resultaat naar `data/build/`:

- **fase A** leest de dumps en schrijft de ruwe credits naar `data/build/raw.bin`
  (`cargo run --release -p ingest -- read`);
- **fase B** bouwt daaruit het netwerk `data/build/network.bin`
  (`cargo run --release -p ingest -- build`). Zo kun je het netwerk opnieuw
  bouwen zonder de dumps opnieuw te lezen.

Andere mappen kies je met `--dumps` en `--build`.

## De server starten

```sh
cargo run --release -p server
```

Open daarna <http://localhost:3000>. De server laadt `data/build/network.bin`
en serveert de webpagina uit `web/dist/`. Zie `--help` voor andere mappen of
een andere poort.

## Ontwikkelen

- Tests: `cargo test` (backend) en `npm run typecheck` in `web/`.
- De webpagina met hot reload: start de server, en daarna `npm run dev` in
  `web/`; API-verzoeken gaan dan door naar poort 3000.
- De backend-tests draaien op een **mini-Discogs**: kleine, handgeschreven
  dumps in het echte Discogs-formaat in `fixtures/mini-discogs/`. De tests
  zippen ze zoals de echte dumps, halen ze door de hele ingest en bevragen dan
  de API.

## Opbouw

| Map              | Wat                                                            |
| ---------------- | -------------------------------------------------------------- |
| `crates/ingest`  | Leest de dumps (fase A) en bouwt het netwerk (fase B)          |
| `crates/graph`   | Netwerk-kern: bestandsformaat, laden, padzoeken, naamzoeken    |
| `crates/server`  | Lokale webserver (Axum): API en de gebouwde webpagina          |
| `web`            | Webpagina: Vite + React + TypeScript + Tailwind                |

Woordenlijst: [`CONTEXT.md`](CONTEXT.md). Beslissingen: [`docs/adr/`](docs/adr/).

Data van [Discogs](https://www.discogs.com/).
