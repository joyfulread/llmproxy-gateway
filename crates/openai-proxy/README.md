# OpenAI Proxy

## TODO
- better image size reader

## Proxy Flow

input: (API KEY, request (decoded chat completion request))

step1: verify and decode API KEY -> (user_id(int), has_sub_account(bool), api_key_id(bytes))

step2: freeze order in pending transactions (ensure that the user has at least enough positive credit for data usage)

step3: from request -> get (model, data usage, & compute token usage)

freeze order in pending transactions
