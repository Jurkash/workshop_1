using System.Globalization;
using System.Net;

using LeoHR.Server.Features.OnboardingFlows.Dto;
using LeoHR.Server.Features.OnboardingTypes.Dto;
using LeoHR.Server.IntegrationTests.Infrastructure;
using LeoHR.Server.Models.Entities.LeoHr;
using LeoHR.Server.Shared.Employees;

namespace LeoHR.Server.IntegrationTests.Onboarding;

// "Starting soon" and "a type's flows": two read-only lists over onboarding flows.
[Collection(ApiCollection.Name)]
public sealed class OnboardingFlowListTests(LeoHrApiFactory factory)
{
    // "HR Assistant" is the seeded allowed position for a flow's responsible person.
    private const string ResponsiblePosition = "HR Assistant";

    // Far enough ahead that no other test's flows share the week, and still within the one-year start window.
    private static readonly DateOnly today = DateOnly.FromDateTime(DateTime.UtcNow).AddDays(200);

    private readonly HttpClient admin = factory.ClientFor(TestUser.OnboardingAdmin(factory.Employees.Add().Id));

    [Fact]
    public async Task Starting_soon_lists_flows_from_today_through_the_next_seven_days_in_start_order()
    {
        ApiEmployee responsible = factory.Employees.Add(position: ResponsiblePosition);
        int typeId = await CreateType();
        int lastDay = await CreateFlow(typeId, responsible.Id, today.AddDays(7));
        int yesterday = await CreateFlow(typeId, responsible.Id, today.AddDays(-1));
        int first = await CreateFlow(typeId, responsible.Id, today);
        int tooLate = await CreateFlow(typeId, responsible.Id, today.AddDays(8));

        List<StartingSoonFlowDto> flows = await admin.GetOk<List<StartingSoonFlowDto>>(StartingSoonUrl(today));

        HashSet<int> created = [first, lastDay, yesterday, tooLate];
        Assert.Equal([first, lastDay], flows.Select(f => f.Id).Where(created.Contains));
        Assert.Equal(responsible.FullName, flows.Single(f => f.Id == first).ResponsiblePersonName);
    }

    [Fact]
    public async Task Starting_soon_requires_today()
    {
        HttpResponseMessage response = await admin.GetAsync("api/onboarding/flows/starting-soon");

        Assert.Equal(HttpStatusCode.BadRequest, response.StatusCode);
    }

    [Fact]
    public async Task A_types_flows_are_its_own_newest_start_first()
    {
        ApiEmployee responsible = factory.Employees.Add(position: ResponsiblePosition);
        int typeId = await CreateType();
        int otherTypeId = await CreateType();
        int earlier = await CreateFlow(typeId, responsible.Id, today.AddDays(10));
        int later = await CreateFlow(typeId, responsible.Id, today.AddDays(20));
        await CreateFlow(otherTypeId, responsible.Id, today.AddDays(15));

        List<TypeFlowDto> flows = await admin.GetOk<List<TypeFlowDto>>($"api/onboarding/types/{typeId}/flows");

        Assert.Equal([later, earlier], flows.Select(f => f.Id));
        Assert.Equal(today.AddDays(20), flows[0].StartDate);
    }

    [Fact]
    public async Task A_types_flows_are_for_admins_and_an_unknown_type_is_not_found()
    {
        int typeId = await CreateType();
        HttpClient writer = factory.ClientFor(TestUser.OnboardingWriter(factory.Employees.Add().Id));

        HttpResponseMessage asWriter = await writer.GetAsync($"api/onboarding/types/{typeId}/flows");
        HttpResponseMessage unknown = await admin.GetAsync($"api/onboarding/types/{int.MaxValue}/flows");

        Assert.Equal(HttpStatusCode.Forbidden, asWriter.StatusCode);
        Assert.Equal(HttpStatusCode.NotFound, unknown.StatusCode);
    }

    private async Task<int> CreateType()
    {
        int templateId = await OnboardingSetup.CreateTemplate(admin, "hr_assistant");
        OnboardingTypeDto type = await (await admin.PostJson(
            "api/onboarding/types", OnboardingSetup.TypeRequest($"Test type {Guid.NewGuid():N}", [templateId])))
            .ReadOk<OnboardingTypeDto>();
        return type.Id;
    }

    private async Task<int> CreateFlow(int typeId, string responsibleId, DateOnly startDate)
    {
        OnboardingFlowDto flow = await (await admin.PostJson("api/onboarding/flows", new CreateOnboardingFlowRequest(
            "New Hire", Position: null, EmploymentType.FullTime, startDate,
            Level: null, responsibleId, typeId, OptionalTemplateIds: null))).ReadOk<OnboardingFlowDto>();
        return flow.Id;
    }

    private static string StartingSoonUrl(DateOnly day)
    {
        return $"api/onboarding/flows/starting-soon?today={day.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture)}";
    }
}
