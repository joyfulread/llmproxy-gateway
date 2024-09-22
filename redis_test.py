# %%
import redis
client = redis.Redis(host='localhost', port=6379, decode_responses=True)

# %%
START_LUA = """
local count_key = KEYS[1]
local concurrency_limit = tonumber(ARGV[1])
local ttl = tonumber(ARGV[2])

local current_count = tonumber(redis.call('GET', count_key)) or 0

if current_count < concurrency_limit then
    redis.call('INCR', count_key)
    redis.call('EXPIRE', count_key, ttl)
    return true
else
    return false
end
"""

END_LUA = """
-- Lua script for end function
local count_key = KEYS[1]

local new_count = tonumber(redis.call('DECR', count_key))

if new_count <= 0 then
    redis.call('DEL', count_key)
end
"""
client.script_flush("SYNC")
client.register_script(START_LUA)
client.register_script(END_LUA)

# %%
client.eval(START_LUA, 1, "test", "1", "10")

# %%
client.eval(END_LUA, 1, "test")
# %%
client.get("test")
