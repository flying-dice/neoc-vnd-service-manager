-- The workloads service_manager is measured and specified with, defined once. Plain Luau that runs unchanged under neoc
-- and under Lute: bench.lua and bench.lute.luau time the same operations over the same seeds, and benches/units.rs
-- counts the instructions of the same calls.
--
-- Everything here is the in-memory manager (`mock`), never an operating system's: a bench must not ask or change the
-- services of the machine it runs on.
local workloads = {}

-- `count` services, as other programs would have registered them: every field the mock keeps, a state that varies.
function workloads.seeds(count)
    local states = { "running", "stopped", "failed" }
    local restarts = { "never", "always", "on_failure" }
    local seeds = {}
    for i = 1, count do
        seeds[i] = {
            -- zero-padded, so the label order is the order they were made in
            label = string.format("service-%05d", count - i + 1),
            description = "Service number " .. i,
            state = states[i % #states + 1],
            autostart = i % 2 == 0,
            program = "/usr/sbin/service-" .. i,
            args = { "--config", "/etc/service-" .. i .. ".conf", "--verbose" },
            working_directory = "/var/lib/service-" .. i,
            environment = { LANG = "C", SERVICE_ID = tostring(i) },
            restart = restarts[i % #restarts + 1],
            restart_delay_secs = i % 30,
        }
    end
    return seeds
end

-- The sizes the benches time: a machine's handful of interesting services, and a busy server's thousands.
workloads.sizes = { small = 25, large = 2000 }

-- The label of the service in the middle, for the operations that name one.
function workloads.label(count)
    return string.format("service-%05d", count // 2)
end

return workloads
