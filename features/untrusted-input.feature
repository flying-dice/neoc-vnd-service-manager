Feature: Refuse what could change the meaning of a service definition
  As a person who passes names and settings that someone else typed
  I want anything that could write a second setting into a definition, or be read as an option, refused up front
  So that a service never runs something nobody meant

  Scenario Outline: A label that is not a name is refused before any manager is asked
    When I run this script:
      """
      local manager = service_manager.mock()
      local _, err = manager:install({ label = <label>, program = "/bin/sh" })
      return err.kind .. " " .. #assert(manager:list())
      """
    Then I get the value "invalid_input 0"

    Examples:
      | label                       |
      | ""                          |
      | "-rf"                       |
      | "--now"                     |
      | ".hidden"                   |
      | "a b"                       |
      | "a/b"                       |
      | "a" .. string.char(10) .. "ExecStart=/bin/evil"    |
      | "tab" .. string.char(9) .. "here"                 |
      | string.rep("a", 201)        |

  Scenario Outline: A value with a control character is refused, so it cannot add a setting
    When I run this script:
      """
      local manager = service_manager.mock()
      local _, err = manager:install({ label = "app", program = "/bin/sh", <option> })
      return err.kind
      """
    Then I get the value "invalid_input"

    Examples:
      | option                                                  |
      | description = "a" .. string.char(10) .. "ExecStart=/bin/evil"                  |
      | args = { "ok", "a" .. string.char(10) .. "b" }                                 |
      | args = { "nul" .. string.char(0) .. "byte" }                                  |
      | environment = { A = "1" .. string.char(10) .. "[Service]" }                    |
      | environment = { ["A B"] = "1" }                         |
      | environment = { ["1A"] = "1" }                          |
      | environment = { ["A=B"] = "1" }                         |
      | user = "root" .. string.char(10) .. "nobody"                                   |
      | user = ""                                               |
      | restart_delay_secs = 86401                              |
      | working_directory = "relative"                          |
      | working_directory = "/nowhere/at/all"                   |

  Scenario Outline: A program must be an absolute path of an executable file
    When I run this script:
      """
      local manager = service_manager.mock()
      local _, err = manager:install({ label = "app", program = <program> })
      return err.kind
      """
    Then I get the value "invalid_input"

    Examples:
      | program                        |
      | ""                             |
      | "sh"                           |
      | "./sh"                         |
      | "/"                            |
      | "/bin"                         |
      | "/nowhere/no-such-program"     |
      | "/bin/sh" .. string.char(10) .. "/bin/evil"           |

  Scenario Outline: A change is held to the same rules as a registration
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app" } })
      local _, err = manager:configure("app", { <option> })
      return err.kind
      """
    Then I get the value "invalid_input"

    Examples:
      | option                                |
      | description = "a" .. string.char(10) .. "b"                  |
      | program = "relative"                  |
      | args = { "a" .. string.char(10) .. "b" }                     |
      | environment = { ["A B"] = "1" }       |
      | restart_delay_secs = 86401            |

  Scenario: A change must change something
    When I run this script:
      """
      local _, err = service_manager.mock({ { label = "app" } }):configure("app", {})
      return err.kind
      """
    Then I get the value "invalid_input"

  Scenario Outline: The name of a service that is already there is refused when it could be read as an option or a path
    When I run this script:
      """
      local manager = service_manager.mock()
      local _, err = manager:get(<label>)
      return err.kind
      """
    Then I get the value "invalid_input"

    Examples:
      | label                 |
      | ""                    |
      | "-rf"                 |
      | "../etc"              |
      | "a/b"                 |
      | "a" .. string.char(10) .. "b"                |
      | string.rep("a", 256)  |

  Scenario: A name the manager itself made, with spaces, is still a name
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "Print Spooler" } })
      return assert(manager:start("Print Spooler")).label
      """
    Then I get the value "Print Spooler"

  Scenario: Too many arguments or variables are refused
    When I run this script:
      """
      local manager = service_manager.mock()
      local args, env = {}, {}
      for i = 1, 1025 do
        args[i] = "a"
        env["V" .. i] = "v"
      end
      local _, many_args = manager:install({ label = "app", program = "/bin/sh", args = args })
      local _, many_env = manager:install({ label = "app", program = "/bin/sh", environment = env })
      return many_args.kind .. " " .. many_env.kind
      """
    Then I get the value "invalid_input invalid_input"

  Scenario: A very long text is refused
    When I run this script:
      """
      local _, err = service_manager.mock():install({ label = "app", program = "/bin/sh", description = string.rep("x", 4097) })
      return err.kind
      """
    Then I get the value "invalid_input"
