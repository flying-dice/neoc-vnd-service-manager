Feature: See the services of the machine
  As a person who manages a machine's services from a script
  I want every service the manager has, whoever registered it, and each one by its label
  So that I can show and act on what is really there

  Scenario: Every service is listed, by label, whoever registered it
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "nginx" }, { label = "cups" }, { label = "avahi" } })
      local labels = {}
      for _, service in assert(manager:list()) do
        table.insert(labels, service.label)
      end
      return labels
      """
    Then I get the value { "avahi", "cups", "nginx" }

  Scenario: A service is reported as the manager has it
    When I run this script:
      """
      local manager = service_manager.mock({ {
        label = "nginx",
        description = "A web server",
        state = "running",
        autostart = true,
        program = "/usr/sbin/nginx",
        args = { "-g", "daemon off;" },
        environment = { LANG = "C" },
        restart = "always",
        restart_delay_secs = 2,
      } })
      return assert(manager:get("nginx"))
      """
    Then I get the value { label = "nginx", description = "A web server", state = "running", autostart = true, program = "/usr/sbin/nginx", args = { "-g", "daemon off;" }, environment = { LANG = "C" }, restart = "always", restart_delay_secs = 2 }

  Scenario: A service with nothing said about it is stopped and does not start by itself
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "quiet" } })
      return assert(manager:get("quiet"))
      """
    Then I get the value { label = "quiet", state = "stopped", autostart = false }

  Scenario: Asking for a service the manager does not have is not an error
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "nginx" } })
      local service, err = manager:get("absent")
      return service == nil and err == nil
      """
    Then I get the value true

  Scenario: A manager with no services lists an empty list
    When I run this script:
      """
      return #assert(service_manager.mock():list())
      """
    Then I get the value 0

  Scenario: What was asked is what the manager has now, not what it had before
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "web", state = "running" } })
      local before = assert(manager:get("web")).state
      assert(manager:stop("web"))
      return before .. " then " .. assert(manager:get("web")).state
      """
    Then I get the value "running then stopped"

  Scenario: Each manager is its own: services of one mock are not in another
    When I run this script:
      """
      local first = service_manager.mock({ { label = "only-in-first" } })
      local second = service_manager.mock()
      return #assert(first:list()) .. " and " .. #assert(second:list())
      """
    Then I get the value "1 and 0"
