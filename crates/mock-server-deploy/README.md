# Test use server

The server upon get /,
returns http 200 with "hello world",
and send back the AUTH header from the request if any.

The server upon post /,
return http 200 with the content of the request body,
and send back the AUTH header from the request if any.

The server endpoint /api
return the total number of requests on any methods,
and send back the AUTH header from the request if any.
