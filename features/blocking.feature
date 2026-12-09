Feature: A call returns when the manager has answered
  As a script author
  I want every call to give its answer where I made it, with nothing left running behind it
  So that I can write straight-line code, in a coroutine or out of one

  Scenario: A call made inside a coroutine returns its answer without yielding
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app" } })
      local co = coroutine.create(function()
        return assert(manager:start("app")).state
      end)
      local ok, state = coroutine.resume(co)
      return tostring(ok) .. " " .. tostring(state) .. " " .. coroutine.status(co)
      """
    Then I get the value "true running dead"

  Scenario: Two handles of one manager are the same manager
    When I run this script:
      """
      local manager = service_manager.mock({ { label = "app" } })
      local same = manager
      assert(same:start("app"))
      return assert(manager:get("app")).state
      """
    Then I get the value "running"
