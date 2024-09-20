local limit_key = KEYS[1]

-- Dynamically generate the minute and day keys from the base limit key
local minute_key = 'RATE_LIMIT_M:' .. limit_key
local day_key = 'RATE_LIMIT_D:' .. limit_key

-- Define limit arguments
local RPM = tonumber(ARGV[1])         -- Requests per minute limit
local TPM = tonumber(ARGV[2])         -- Tokens per minute limit
local IPM = tonumber(ARGV[3])         -- Images per minute limit
local RPD = tonumber(ARGV[4])         -- Requests per day limit
local TPD = tonumber(ARGV[5])         -- Tokens per day limit
local IPD = tonumber(ARGV[6])         -- Images per day limit
local token_count = tonumber(ARGV[7]) -- Token increment
local image_count = tonumber(ARGV[8]) -- Image increment

-- Increment total
local request_increment = 1

-- Fixed durations for minute and day windows
local WINDOW_DURATION_MINUTE = 60
local WINDOW_DURATION_DAY = 86400

-- Status codes
local STATUS_OK = 0
local STATUS_MINUTE_LIMIT_EXCEEDED = -1
local STATUS_DAY_LIMIT_EXCEEDED = -2

-- Initialization and retrieval of counts
local function initialize_and_get_counts(key, window_duration)
    local initialized = redis.call('EXISTS', key) == 1
    if not initialized then
        redis.call('HMSET', key, 'R', 0, 'T', 0, 'I', 0)
        redis.call('EXPIRE', key, window_duration)
    end
    local counts = redis.call('HMGET', key, 'R', 'T', 'I')
    return {
        R = tonumber(counts[1]) or 0,
        T = tonumber(counts[2]) or 0,
        I = tonumber(counts[3]) or 0
    }
end

local minute_counts = initialize_and_get_counts(minute_key, WINDOW_DURATION_MINUTE)
local day_counts = initialize_and_get_counts(day_key, WINDOW_DURATION_DAY)

-- Get the remaining time to live (TTL) for the keys
local minute_ttl = redis.call('TTL', minute_key)
local day_ttl = redis.call('TTL', day_key)

-- Check if increments would exceed any of the limits
local exceed_minute_requests = minute_counts.R + request_increment > RPM
local exceed_minute_tokens = minute_counts.T + token_count > TPM
local exceed_minute_images = minute_counts.I + image_count > IPM
local exceed_day_requests = day_counts.R + request_increment > RPD
local exceed_day_tokens = day_counts.T + token_count > TPD
local exceed_day_images = day_counts.I + image_count > IPD

if exceed_day_requests or exceed_day_tokens or exceed_day_images then
    return {
        STATUS_DAY_LIMIT_EXCEEDED,
        RPM - minute_counts.R,
        TPM - minute_counts.T,
        IPM - minute_counts.I,
        RPD - day_counts.R,
        TPD - day_counts.T,
        IPD - day_counts.I,
        day_ttl
    }
elseif exceed_minute_requests or exceed_minute_tokens or exceed_minute_images then
    return {
        STATUS_MINUTE_LIMIT_EXCEEDED,
        RPM - minute_counts.R,
        TPM - minute_counts.T,
        IPM - minute_counts.I,
        RPD - day_counts.R,
        TPD - day_counts.T,
        IPD - day_counts.I,
        minute_ttl
    }
else
    -- Increment the counters
    redis.call('HINCRBY', minute_key, 'R', request_increment)
    redis.call('HINCRBY', minute_key, 'T', token_count)
    redis.call('HINCRBY', minute_key, 'I', image_count)

    redis.call('HINCRBY', day_key, 'R', request_increment)
    redis.call('HINCRBY', day_key, 'T', token_count)
    redis.call('HINCRBY', day_key, 'I', image_count)

    return {
        STATUS_OK,
        RPM - minute_counts.R - request_increment,
        TPM - minute_counts.T - token_count,
        IPM - minute_counts.I - image_count,
        RPD - day_counts.R - request_increment,
        TPD - day_counts.T - token_count,
        IPD - day_counts.I - image_count,
        minute_ttl
    }
end
