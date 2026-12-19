# Zoeken in eigen data, de Discogs API alleen voor plaatjes

Het pad wordt altijd gezocht in onze eigen, vooraf ingelezen kopie van de Discogs-dumps, nooit via de Discogs API. De API gebruiken we alleen voor artiestfoto's en albumhoezen, omdat die niet in de dumps zitten. De API is beperkt tot ongeveer 60 verzoeken per minuut en zou een pad zoeken door miljoenen artiesten onmogelijk maken. De server haalt de plaatjes op met een eigen token en bewaart ze, zodat elke foto maar één keer wordt opgevraagd.
