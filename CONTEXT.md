# Hop Count

Hop Count vindt de kortste keten van echte samenwerkingen tussen twee muziekartiesten, met bij elke stap hoe ze samenwerkten. De data komt uit Discogs.

## Taal

### Het netwerk

**Artiest**:
Eén artiest zoals Discogs die kent: een persoon of een groep. Een groep is zelf ook een artiest. Aliassen horen bij dezelfde artiest.
_Vermijd_: act, muzikant, node

**Alias**:
Een andere naam waaronder een artiest muziek uitbracht, zoals Viktor Vaughn voor MF DOOM. Een alias is geen aparte artiest.
_Vermijd_: pseudoniem, artiestennaam

**Verbinding**:
Twee artiesten die echt hebben samengewerkt, "samen in de kamer", van één van de soorten feature, productie of bandlid. Sessiemuzikanten, schrijvers, componisten, mixen, mastering, samples en remixes tellen niet, ook niet als een componist als hoofdartiest op een klassieke plaat staat.
_Vermijd_: link, edge, relatie, connectie

**Feature**:
Twee artiesten staan samen als artiest op hetzelfde nummer. Elke gastartiest is verbonden met de hoofdartiest; gastartiesten onderling alleen als er hooguit drie artiesten op het nummer staan.
_Vermijd_: gastoptreden, collab

**Productie**:
De ene artiest produceerde een nummer of album van de andere. Een executive producer telt niet.
_Vermijd_: beat, credit

**Bandlid**:
Een persoon zit, of zat, in een groep.
_Vermijd_: lidmaatschap, member

### Het resultaat

**Pad**:
De kortste keten van verbindingen tussen een van-artiest en een naar-artiest. Zijn er meerdere even korte, dan is het pad de sterkste: met de meeste samen gemaakte nummers.
_Vermijd_: route, chain, keten

**Hop**:
Eén stap in een pad: precies één verbinding. In de code en de API heet een hop samen met zijn bewijsnummer een `Link` (`links[i]` ligt tussen `artists[i]` en `artists[i+1]`), naar het ontwerp-onderdeel HopLink. Dat is alleen een naam in de code; in tekst blijft het "hop" of "verbinding".
_Vermijd_: sprong, stap, graad

**Bewijsnummer**:
Het nummer dat bij een verbinding getoond wordt als bewijs dat de twee artiesten samenwerkten. Bij een productie op albumniveau is het bewijs het album.
_Vermijd_: voorbeeldnummer, track

**Onofficiële release**:
Een release die niet door de artiest of het label is uitgebracht, zoals een bootleg of een leak. Telt niet mee.
_Vermijd_: bootleg, illegale persing

**Naamgenoten**:
Verschillende artiesten met dezelfde naam, zoals de twee bands die Nirvana heten.
_Vermijd_: dubbele namen, duplicaten
