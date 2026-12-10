using System.Globalization;
using System.Net;

using LeoHR.Server.Features.KnowledgeEvaluations;
using LeoHR.Server.IntegrationTests.Infrastructure;
using LeoHR.Server.IntegrationTests.Promotions;
using LeoHR.Server.Models.Entities.LeoHr;

namespace LeoHR.Server.IntegrationTests.KnowledgeEvaluations;

[Collection(ApiCollection.Name)]
public sealed class OverdueKnowledgeEvaluationTests(LeoHrApiFactory factory)
{
    // A date in the past can't be picked, so the evaluation is dated ahead and "today" is moved past it instead.
    private static readonly DateOnly evaluationDate = DateOnly.FromDateTime(DateTime.UtcNow).AddDays(2);

    [Fact]
    public async Task A_planned_evaluation_is_overdue_only_once_its_date_has_passed()
    {
        (PromotionScenario scenario, int evaluationId) = await CreatePlannedEvaluation(evaluationDate);

        List<OverdueKnowledgeEvaluationDto> onTheDay = await GetOverdue(scenario.Hr, evaluationDate);
        List<OverdueKnowledgeEvaluationDto> dayAfter = await GetOverdue(scenario.Hr, evaluationDate.AddDays(1));

        Assert.DoesNotContain(onTheDay, e => e.Id == evaluationId);
        OverdueKnowledgeEvaluationDto overdue = Assert.Single(dayAfter, e => e.Id == evaluationId);
        Assert.Equal(scenario.Employee.FullName, overdue.EmployeeName);
        Assert.Equal(evaluationDate, overdue.EvaluationDate);
    }

    [Fact]
    public async Task An_evaluation_with_a_recorded_result_is_never_overdue()
    {
        (PromotionScenario scenario, int evaluationId) = await CreatePlannedEvaluation(evaluationDate);
        await (await scenario.Hr.PatchJson($"api/knowledge-evaluations/{evaluationId}", new UpdateKnowledgeEvaluationRequest(
            KnowledgeEvaluationStatus.Unsuccessful, EvaluationDate: evaluationDate))).EnsureSuccess();

        List<OverdueKnowledgeEvaluationDto> overdue = await GetOverdue(scenario.Hr, evaluationDate.AddDays(1));

        Assert.DoesNotContain(overdue, e => e.Id == evaluationId);
    }

    [Fact]
    public async Task An_evaluation_without_a_date_is_not_overdue()
    {
        (PromotionScenario scenario, int evaluationId) = await CreatePlannedEvaluation(date: null);

        List<OverdueKnowledgeEvaluationDto> overdue = await GetOverdue(scenario.Hr, evaluationDate.AddDays(300));

        Assert.DoesNotContain(overdue, e => e.Id == evaluationId);
    }

    [Fact]
    public async Task Only_HR_managers_see_overdue_evaluations_and_today_is_required()
    {
        (PromotionScenario scenario, _) = await CreatePlannedEvaluation(date: null);

        HttpResponseMessage asEmployee = await scenario.EmployeeClient.GetAsync(OverdueUrl(evaluationDate));
        HttpResponseMessage withoutToday = await scenario.Hr.GetAsync("api/knowledge-evaluations/overdue");

        Assert.Equal(HttpStatusCode.Forbidden, asEmployee.StatusCode);
        Assert.Equal(HttpStatusCode.BadRequest, withoutToday.StatusCode);
    }

    private async Task<(PromotionScenario Scenario, int EvaluationId)> CreatePlannedEvaluation(DateOnly? date)
    {
        PromotionScenario scenario = await PromotionScenario.Create(factory, requiredScore: 20, KeRequirement.Junior);
        KnowledgeEvaluationDto evaluation = await (await scenario.EmployeeClient.PostJson(
            $"api/knowledge-evaluations/promotion/{scenario.PromotionId}",
            new RequestKnowledgeEvaluationRequest(evaluationDate, KnowledgeEvaluationOption.OnDate)))
            .ReadOk<KnowledgeEvaluationDto>();
        if (date is not null)
        {
            await (await scenario.Hr.PatchJson($"api/knowledge-evaluations/{evaluation.Id}", new UpdateKnowledgeEvaluationRequest(
                KnowledgeEvaluationStatus.Planned, EvaluationDate: date))).EnsureSuccess();
        }

        return (scenario, evaluation.Id);
    }

    private static Task<List<OverdueKnowledgeEvaluationDto>> GetOverdue(HttpClient client, DateOnly today)
    {
        return client.GetOk<List<OverdueKnowledgeEvaluationDto>>(OverdueUrl(today));
    }

    private static string OverdueUrl(DateOnly today)
    {
        return $"api/knowledge-evaluations/overdue?today={today.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture)}";
    }
}
