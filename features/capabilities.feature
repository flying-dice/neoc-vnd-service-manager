Feature: Know what a manager can do before asking
  As the author of a settings screen
  I want to be told which options a manager keeps, can change and reports
  So that I offer a person only what will work, and show the rest as unavailable

  Scenario: A mock keeps every option but the user
    When I run this script:
      """
      local capabilities = service_manager.mock():capabilities()
      return capabilities.kind .. " " .. capabilities.level .. " " .. table.concat(capabilities.install_options, ",")
      """
    Then I get the value "mock system args,description,working_directory,environment,autostart,restart,restart_delay_secs"

  Scenario: A mock can change every option of a service, program included
    When I run this script:
      """
      return service_manager.mock():capabilities().configurable
      """
    Then I get the value { "autostart", "description", "program", "args", "working_directory", "environment", "restart", "restart_delay_secs" }

  Scenario: A mock reports the fields it keeps and no more
    When I run this script:
      """
      return service_manager.mock():capabilities().reported
      """
    Then I get the value { "description", "state", "state_detail", "autostart", "program", "args", "working_directory", "environment", "restart", "restart_delay_secs" }

  Scenario: An option the manager does not keep is refused by name and nothing is registered
    When I run this script:
      """
      local manager = service_manager.mock()
      local _, err = manager:install({ label = "app", program = "/bin/sh", user = "daemon" })
      return err.kind .. " " .. tostring(err.option) .. " " .. #assert(manager:list())
      """
    Then I get the value "unsupported user 0"
