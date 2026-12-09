Feature: Register, run and remove a service
  As a person who ships a program that has to keep running
  I want to register it, start it, stop it and remove it, and to see what it is doing at each step
  So that a script can install and operate a service without reading the manager's own tools

  Scenario: A registered service is stopped until it is started
    When I run this script:
      """
      local manager = service_manager.mock()
      local service = assert(manager:install({ label = "app", program = "/bin/sh", args = { "-c", "true" } }))
      return service.state .. " " .. service.program .. " " .. table.concat(service.args, " ") .. " " .. tostring(service.autostart)
      """
    Then I get the value "stopped /bin/sh -c true false"

  Scenario: Registering with autostart says so
    When I run this script:
      """
      local manager = service_manager.mock()
      return assert(manager:install({ label = "app", program = "/bin/sh", autostart = true })).autostart
      """
    Then I get the value true

  Scenario: Everything given at registration is kept and reported
    When I run this script:
      """
      local manager = service_manager.mock()
      local service = assert(manager:install({
        label = "app",
        program = "/bin/sh",
        description = "My app",
        working_directory = "/",
        environment = { MODE = "test" },
        restart = "on_failure",
        restart_delay_secs = 3,
      }))
      return service
      """
    Then I get the value { label = "app", description = "My app", state = "stopped", autostart = false, program = "/bin/sh", args = {}, working_directory = "/", environment = { MODE = "test" }, restart = "on_failure", restart_delay_secs = 3 }

  Scenario: Starting a service and answering what it now is
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app" } })
      return assert(manager:start("app")).state
      """
    Then I get the value "running"

  Scenario: Starting a service that is running is not an error
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", state = "running" } })
      return assert(manager:start("app")).state
      """
    Then I get the value "running"

  Scenario: Stopping a service
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", state = "running" } })
      return assert(manager:stop("app")).state
      """
    Then I get the value "stopped"

  Scenario: Restarting a service that failed runs it again
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", state = "failed" } })
      return assert(manager:restart("app")).state
      """
    Then I get the value "running"

  Scenario: A service that cannot be started says why and stays failed
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "broken", broken = true } })
      local _, err = manager:start("broken")
      local failed = assert(manager:get("broken"))
      return err.kind .. " " .. failed.state .. " " .. tostring(failed.state_detail)
      """
    Then I get the value "failed failed exit-code"

  Scenario: Removing a service takes its registration away
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "old" }, { label = "kept" } })
      assert(manager:uninstall("old"))
      local labels = {}
      for _, service in assert(manager:list()) do
        table.insert(labels, service.label)
      end
      return labels
      """
    Then I get the value { "kept" }

  Scenario: A whole life, from registration to removal
    When I run this script:
      """
      local manager = service_manager.mock()
      assert(manager:install({ label = "app", program = "/bin/sh" }))
      local steps = {}
      table.insert(steps, assert(manager:start("app")).state)
      table.insert(steps, assert(manager:restart("app")).state)
      table.insert(steps, assert(manager:stop("app")).state)
      assert(manager:uninstall("app"))
      table.insert(steps, tostring(manager:get("app")))
      return steps
      """
    Then I get the value { "running", "running", "stopped", "nil" }
