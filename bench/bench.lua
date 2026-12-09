-- service_manager's operations for the kit's bench, over the in-memory manager (`mock`): this module under neoc against a
-- Luau implementation of the same documented behaviour on Lute (bench.lute.luau). The two sides do the same calls over
-- the seeds of workloads.lua and must give the same answers (`check`).
--
-- This measures the module's own work (checking a name, finding the service, copying it out as a table) for a mock
-- manager. It says nothing about the speed of an operating system's manager: that is `systemctl`, `launchctl` or
-- `sc.exe`, and a bench must not ask the services of the machine it runs on.
local harness = require("harness")
local workloads = require("workloads")
local service_manager = require("service_manager")

local operations = {}
for _, size in ipairs({ "small", "large" }) do
    local count = workloads.sizes[size]
    local manager = service_manager.mock(workloads.seeds(count))
    local label = workloads.label(count)
    table.insert(operations, {
        name = "list_" .. size,
        fn = function()
            return manager:list()
        end,
    })
    table.insert(operations, {
        name = "get_" .. size,
        fn = function()
            return manager:get(label)
        end,
        input = label,
    })
end

local manager = service_manager.mock(workloads.seeds(workloads.sizes.small))
local label = workloads.label(workloads.sizes.small)
table.insert(operations, {
    name = "start",
    fn = function()
        return manager:start(label)
    end,
})
table.insert(operations, {
    name = "stop",
    fn = function()
        return manager:stop(label)
    end,
})
table.insert(operations, {
    name = "configure",
    fn = function()
        return manager:configure(label, { autostart = true, restart = "always", restart_delay_secs = 7 })
    end,
})
harness.run(operations)
