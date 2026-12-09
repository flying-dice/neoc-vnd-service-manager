Feature: Change a service without touching the rest of it
  As an administrator
  I want to change one setting of a service, whoever registered it
  So that everything else about it stays exactly as it was

  Scenario: Only the settings given change
    When I run this script:
      """
      local manager = service_manager.mock({ {
        label = "nginx",
        description = "A web server",
        state = "running",
        autostart = true,
        program = "/usr/sbin/nginx",
        restart = "always",
        restart_delay_secs = 2,
      } })
      return assert(manager:configure("nginx", { autostart = false }))
      """
    Then I get the value { label = "nginx", description = "A web server", state = "running", autostart = false, program = "/usr/sbin/nginx", restart = "always", restart_delay_secs = 2 }

  Scenario: Several settings change together
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", program = "/bin/old" } })
      local changed = assert(manager:configure("app", {
        description = "Now described",
        program = "/bin/ls",
        args = { "--serve" },
        working_directory = "/",
        environment = { A = "1" },
        restart = "never",
        restart_delay_secs = 9,
        autostart = true,
      }))
      return changed
      """
    Then I get the value { label = "app", description = "Now described", state = "stopped", autostart = true, program = "/bin/ls", args = { "--serve" }, working_directory = "/", environment = { A = "1" }, restart = "never", restart_delay_secs = 9 }

  Scenario: The arguments are replaced whole
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", args = { "a", "b", "c" } } })
      return assert(manager:configure("app", { args = { "z" } })).args
      """
    Then I get the value { "z" }

  Scenario: The variables are replaced whole
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", environment = { A = "1", B = "2" } } })
      return assert(manager:configure("app", { environment = { C = "3" } })).environment
      """
    Then I get the value { C = "3" }

  Scenario: A change shows at the next look
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app" } })
      assert(manager:configure("app", { restart = "always" }))
      return assert(manager:get("app")).restart
      """
    Then I get the value "always"

  Scenario: A change does not start or stop the service
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app", state = "running" } })
      return assert(manager:configure("app", { autostart = true })).state
      """
    Then I get the value "running"

  Scenario: A change to a service that is not there is reported
    When I run this script:
      """
      local manager = service_manager.mock()
      local _, err = manager:configure("absent", { autostart = true })
      return err.kind .. " " .. err.label
      """
    Then I get the value "not_found absent"
