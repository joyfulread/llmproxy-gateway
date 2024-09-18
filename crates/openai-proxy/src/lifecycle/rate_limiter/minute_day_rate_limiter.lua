local minute_key = KEYS[1]
local day_key = KEYS[2]

local minute_limit = tonumber(ARGV[1])
local day_limit = tonumber(ARGV[2])
local increment = tonumber(ARGV[3])

-- Fixed durations
local WINDOW_DURATION_MINUTE = 60
local WINDOW_DURATION_DAY = 86400

-- Check and initialize minute and day counters
local minute_count = tonumber(redis.call('GET', minute_key)) or 0
local day_count = tonumber(redis.call('GET', day_key)) or 0

-- Initialize keys if not already set
if minute_count == 0 then
    redis.call('SET', minute_key, 0, 'EX', WINDOW_DURATION_MINUTE)
end
if day_count == 0 then
    redis.call('SET', day_key, 0, 'EX', WINDOW_DURATION_DAY)
end

-- Get the remaining time to live (TTL) for the keys
local minute_ttl = redis.call('TTL', minute_key)
local day_ttl = redis.call('TTL', day_key)

-- Check if the increments would exceed the limits
if (minute_count + increment > minute_limit) or (day_count + increment > day_limit) then
    return { -1, minute_limit - minute_count, day_limit - day_count, minute_ttl, day_ttl }
else
    redis.call('INCRBY', minute_key, increment)
    redis.call('INCRBY', day_key, increment)
    return { 0, minute_limit - minute_count - increment, day_limit - day_count - increment, minute_ttl, day_ttl }
end
