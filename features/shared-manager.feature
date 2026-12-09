Feature: Run a program without it touching the real services
  As a person trying a script on a machine whose services matter
  I want to set one environment variable and have the manager be an in-memory one
  So that the script runs as it would, and nothing real is asked or changed

  # The spec runs every script with NEOC_SERVICE_MANAGER=mock (tests/spec.rs): `manager()` is the process's one mock.

  Scenario: The environment makes the manager a mock with a few services of other programs
    When I run this script:
      """
      local manager = assert(service_manager.manager())
      local labels = {}
      for _, service in assert(manager:list()) do
        table.insert(labels, service.label)
      end
      return manager:capabilities().kind .. " " .. table.concat(labels, ",")
      """
    Then I get the value "mock mock-broken,mock-cups,mock-locked,mock-nginx"

  Scenario: Its services behave like the ones a script seeds
    When I run this script:
      """
      local manager = assert(service_manager.manager())
      local running = assert(manager:get("mock-nginx")).state
      local stopped = assert(manager:stop("mock-nginx")).state
      local _, locked = manager:stop("mock-locked")
      local _, broken = manager:start("mock-broken")
      return running .. " " .. stopped .. " " .. locked.kind .. " " .. broken.kind
      """
    Then I get the value "running stopped permission_denied failed"

  Scenario: Every call of manager() is the same manager
    When I run this script:
      """
      local first = assert(service_manager.manager())
      local second = assert(service_manager.manager())
      assert(first:start("mock-cups"))
      return assert(second:get("mock-cups")).state
      """
    Then I get the value "running"

  Scenario: A mock of its own is not the shared one
    When I run this script:
      """
      local shared = assert(service_manager.manager())
      local own = service_manager.mock()
      return #assert(shared:list()) .. " " .. #assert(own:list())
      """
    Then I get the value "4 0"

  Scenario: The level is not asked of a mock
    When I run this script:
      """
      local manager = assert(service_manager.manager({ level = "user" }))
      return manager:capabilities().kind
      """
    Then I get the value "mock"
