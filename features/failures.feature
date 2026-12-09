Feature: Know why a call failed
  As a person whose script changes services
  I want every refusal to say what kind it is, without my script crashing,
  and a mistake in how I call the library to fail loudly
  So that I can handle a refusal and fix bad code

  Scenario Outline: A refusal is a typed error and not a crash
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "taken" }, { label = "kept", locked = true }, { label = "bad", broken = true } })
      local _, err = <call>
      return err.kind
      """
    Then I get the value "<kind>"

    Examples:
      | call                                                              | kind              |
      | manager:install({ label = "taken", program = "/bin/sh" })         | already_exists    |
      | manager:install({ label = "new", program = "/bin/sh", user = "x" }) | unsupported       |
      | manager:install({ label = "a b", program = "/bin/sh" })           | invalid_input     |
      | manager:install({ label = "new", program = "relative/program" })  | invalid_input     |
      | manager:install({ label = "new", program = "/nowhere/no-such" })  | invalid_input     |
      | manager:uninstall("absent")                                       | not_found         |
      | manager:start("absent")                                           | not_found         |
      | manager:stop("absent")                                            | not_found         |
      | manager:restart("absent")                                         | not_found         |
      | manager:configure("absent", { autostart = true })                 | not_found         |
      | manager:configure("taken", {})                                    | invalid_input     |
      | manager:stop("kept")                                              | permission_denied |
      | manager:uninstall("kept")                                         | permission_denied |
      | manager:configure("kept", { autostart = true })                   | permission_denied |
      | manager:start("bad")                                              | failed            |

  Scenario: A refused change changes nothing
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "kept", state = "running", locked = true } })
      assert(manager:stop("kept") == nil)
      assert(manager:configure("kept", { autostart = true }) == nil)
      local service = assert(manager:get("kept"))
      return service.state .. " " .. tostring(service.autostart)
      """
    Then I get the value "running false"

  Scenario: An error carries what a program needs and what a person reads
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "kept", locked = true } })
      local _, err = manager:stop("kept")
      return err.kind .. "|" .. err.operation .. "|" .. tostring(err.message ~= nil and err.message ~= "")
      """
    Then I get the value "permission_denied|stop|true"

  Scenario: A label already taken is named in the error
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "taken" } })
      local _, err = manager:install({ label = "taken", program = "/bin/sh" })
      return err.label
      """
    Then I get the value "taken"

  Scenario: A service that cannot be started is reported with the operation
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "bad", broken = true } })
      local _, err = manager:start("bad")
      return err.operation
      """
    Then I get the value "start"

  Scenario: An option that does not exist is a programming error, named
    When I call service_manager.mock():install({ label = "app", program = "/bin/sh", nonsense = true })
    Then the call raises "nonsense"

  Scenario: An option of the wrong type is a programming error
    When I call service_manager.mock():install({ label = "app", program = "/bin/sh", autostart = "yes" })
    Then the call raises "autostart"

  Scenario: A label that is not text is a programming error
    When I call service_manager.mock():get(42)
    Then the call raises "string"

  Scenario: An unknown state in a seed is a programming error
    When I call service_manager.mock({ { label = "x", state = "napping" } })
    Then the call raises "napping"

  Scenario: An unknown level is a programming error
    When I call service_manager.manager({ level = "galaxy" })
    Then the call raises "level"
