-- service_manager's Lute reference: the same calls as bench.lua over the same seeds, against a manager written in Luau
-- from the documented behaviour of the in-memory manager (`mock`): a service is a table, a call checks the label,
-- finds the service and answers a copy of it, and `list` answers the copies sorted by label. Lute has no service
-- manager of its own to compare with, and a bench must not ask the services of the machine it runs on, so this is a
-- comparison of the work a script would do to hold services in a table, not of any operating system's manager.
-- Lute hands a script its arguments through @lute/process, so the script passes them to the harness (the kit's
-- runtime=lute among them).
local harness = require("./harness")
local workloads = require("./workloads")
local process = require("@lute/process")

type Service = { [string]: any }

-- A deep copy, as a call answers: the caller must not be able to change the manager's own service.
local function copy(value: any): any
	if type(value) ~= "table" then
		return value
	end
	local clone = {}
	for key, item in value do
		clone[key] = copy(item)
	end
	return clone
end

-- What `existing` refuses: nothing, over 255 bytes, a leading `-`, a control character or a `/`.
local function check_label(label: string)
	if label == "" or #label > 255 or string.sub(label, 1, 1) == "-" or string.find(label, "[%c/]") then
		error("not the name of a service")
	end
end

local function manager(seeds: { Service })
	local services: { [string]: Service } = {}
	for _, seed in seeds do
		local service = copy(seed)
		service.autostart = if service.autostart == nil then false else service.autostart
		service.state = service.state or "stopped"
		services[service.label] = service
	end

	local function existing(label: string): Service
		check_label(label)
		local service = services[label]
		if service == nil then
			error("there is no service " .. label)
		end
		return service
	end

	return {
		list = function()
			local all = {}
			for _, service in services do
				table.insert(all, copy(service))
			end
			table.sort(all, function(a, b)
				return a.label < b.label
			end)
			return all
		end,
		get = function(label: string)
			check_label(label)
			local service = services[label]
			return if service == nil then nil else copy(service)
		end,
		start = function(label: string)
			local service = existing(label)
			service.state = "running"
			service.state_detail = nil
			return copy(existing(label))
		end,
		stop = function(label: string)
			local service = existing(label)
			service.state = "stopped"
			service.state_detail = nil
			return copy(existing(label))
		end,
		configure = function(label: string, patch: Service)
			check_label(label)
			if next(patch) == nil then
				error("a change must set at least one option")
			end
			local service = existing(label)
			for key, value in patch do
				service[key] = copy(value)
			end
			return copy(existing(label))
		end,
	}
end

local operations = {}
for _, size in { "small", "large" } do
	local count = workloads.sizes[size]
	local mock = manager(workloads.seeds(count))
	local label = workloads.label(count)
	table.insert(operations, {
		name = "list_" .. size,
		fn = function()
			return mock.list()
		end,
	})
	table.insert(operations, {
		name = "get_" .. size,
		fn = function()
			return mock.get(label)
		end,
		input = label,
	})
end

local mock = manager(workloads.seeds(workloads.sizes.small))
local label = workloads.label(workloads.sizes.small)
table.insert(operations, {
	name = "start",
	fn = function()
		return mock.start(label)
	end,
})
table.insert(operations, {
	name = "stop",
	fn = function()
		return mock.stop(label)
	end,
})
table.insert(operations, {
	name = "configure",
	fn = function()
		return mock.configure(label, { autostart = true, restart = "always", restart_delay_secs = 7 })
	end,
})
harness.run(operations, process.args)
