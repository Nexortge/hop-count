# Search our own data, use the Discogs API only for images

The path is always searched in our own, pre-loaded copy of the Discogs dumps, never through the Discogs API. We use the API only for artist photos and album covers, because those are not in the dumps. The API is limited to about 60 requests per minute and would make searching a path through millions of artists impossible. The server fetches the images with its own token and stores them, so each photo is requested only once.
