use super::*;

// ─── Issue #23 Tests: Emergency fast track ────────────────────────────────────

#[test]
fn emergency_fast_track_works_for_emergency_campaign() {
    let s = Setup::new();
    let id = s.campaign(); // Goal 1000
    let donor = s.donor(500);

    // Donate 300. Cap is 20% of 1000 = 200.
    s.client.donate(&donor, &id, &300);

    assert_eq!(s.client.emergency_fast_track(&id), 200);
    assert_eq!(s.token.balance(&s.beneficiary), 200);

    let c = s.client.get_campaign(&id);
    assert_eq!(c.emergency_advance, 200);
    assert_eq!(c.released, 200);
}

#[test]
fn emergency_fast_track_capped_by_milestone_zero() {
    let s = Setup::new();
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://flood-relief"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 100, 400, 500],
    );
    let donor = s.donor(1_000);
    s.client.donate(&donor, &id, &1_000);

    // 20% of goal is 200, but milestone 0 is only 100.
    assert_eq!(s.client.emergency_fast_track(&id), 100);
    assert_eq!(s.client.get_campaign(&id).released, 100);

    // Approving milestone 0 pays nothing more and keeps `released` intact.
    s.client.approve_milestone(&id, &s.proof());
    let c = s.client.get_campaign(&id);
    assert_eq!(c.released, 100);
    assert_eq!(c.milestones_released, 1);
    assert_eq!(s.token.balance(&s.beneficiary), 100);
    assert_eq!(s.token.balance(&s.client.address), 900);
}

#[test]
fn emergency_fast_track_limited_by_escrow() {
    let s = Setup::new();
    let id = s.campaign(); // Goal 1000
    let donor = s.donor(500);

    // Donate 100. Cap is 200, but only 100 escrowed.
    s.client.donate(&donor, &id, &100);

    assert_eq!(s.client.emergency_fast_track(&id), 100);
    assert_eq!(s.token.balance(&s.beneficiary), 100);
}

#[test]
fn emergency_fast_track_cannot_exceed_cap() {
    let s = Setup::new();
    let id = s.campaign(); // Goal 1000
    let donor = s.donor(1000);

    // Donate 1000. Cap is 200.
    s.client.donate(&donor, &id, &1000);

    assert_eq!(s.client.emergency_fast_track(&id), 200);

    // Try again -> already taken
    assert_eq!(
        s.client.try_emergency_fast_track(&id),
        Err(Ok(Error::AdvanceAlreadyTaken))
    );
}

#[test]
fn emergency_fast_track_fails_for_non_emergency() {
    let s = Setup::new();
    let donor = s.donor(1000);

    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Climate,
        &String::from_str(&s.env, "ipfs://trees"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 1000],
    );

    s.client.donate(&donor, &id, &1000);

    assert_eq!(
        s.client.try_emergency_fast_track(&id),
        Err(Ok(Error::NotEmergencyCampaign))
    );
}

#[test]
fn emergency_fast_track_authorization() {
    let s = Setup::new();
    let id = s.campaign();

    s.client.remove_verifier(&s.admin, &s.verifier);
    assert_eq!(
        s.client.try_emergency_fast_track(&id),
        Err(Ok(Error::NotVerifier))
    );
}

#[test]
fn emergency_fast_track_accounting_with_milestone_one() {
    let s = Setup::new();
    let id = s.campaign(); // milestones: 300, 300, 400
    let donor = s.donor(1000);

    s.client.donate(&donor, &id, &1000);

    // Fast track takes 200
    s.client.emergency_fast_track(&id);
    assert_eq!(s.token.balance(&s.beneficiary), 200);

    // Approving milestone one (scheduled 300) should only release remaining 100
    let beneficiary_before = s.token.balance(&s.beneficiary);
    let amt = s.client.approve_milestone(&id, &s.proof());
    assert_eq!(amt, 300); // returns scheduled amount
    assert_eq!(s.token.balance(&s.beneficiary) - beneficiary_before, 100);
    assert_eq!(s.token.balance(&s.beneficiary), 300); // 200 + 100

    let c = s.client.get_campaign(&id);
    assert_eq!(c.released, 300); // total released so far
    assert_eq!(c.emergency_advance, 200);
    assert_eq!(c.milestones_released, 1);
}

#[test]
fn approve_milestone_when_advance_equals_milestone_transfers_zero_tokens() {
    let s = Setup::new();
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://advance-equals-milestone"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 200, 800],
    );
    let donor = s.donor(1_000);
    s.client.donate(&donor, &id, &1_000);

    // 20% of 1000 is 200, which equals milestone 0's entire budget.
    assert_eq!(s.client.emergency_fast_track(&id), 200);
    assert_eq!(s.token.balance(&s.beneficiary), 200);
    assert_eq!(s.token.balance(&s.client.address), 800);

    // Approving milestone 0 transfers 0 additional tokens and skips token transfer.
    let amt = s.client.approve_milestone(&id, &s.proof());
    assert_eq!(amt, 200);
    assert_eq!(s.token.balance(&s.beneficiary), 200);
    assert_eq!(s.token.balance(&s.client.address), 800);

    // Only contract events (MilestoneApproved, PledgeSettlement, MilestoneReleased);
    // no token transfer event was emitted.
    let events = s.env.events().all();
    assert_eq!(events.events().len(), 3);
}

#[test]
fn emergency_fast_track_requires_escrow() {
    let s = Setup::new();
    let id = s.campaign();

    assert_eq!(
        s.client.try_emergency_fast_track(&id),
        Err(Ok(Error::AdvanceExceedsEscrow))
    );
}

#[test]
fn emergency_fast_track_cap_overflow_returns_invalid_amount() {
    let s = Setup::new();
    let large_goal = i128::MAX / 1000;
    let milestones = vec![&s.env, large_goal];
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://overflow-goal"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &milestones,
    );

    let donor = s.donor(1_000);
    s.client.donate(&donor, &id, &500);

    // Calling emergency_fast_track with an extreme goal overflows cap calculation and returns InvalidAmount
    assert_eq!(
        s.client.try_emergency_fast_track(&id),
        Err(Ok(Error::InvalidAmount))
    );
}

#[test]
fn emergency_fast_track_deducts_platform_fee_when_advance_equals_milestone_zero() {
    let s = Setup::new();
    let treasury = Address::generate(&s.env);
    s.client.set_platform_fee(&200); // 2%
    s.client.set_treasury(&treasury);

    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://fast-track-fee-full"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 200, 800],
    );
    let donor = s.donor(1_000);
    s.client.donate(&donor, &id, &1_000);

    // 20% of 1000 = 200 (equals milestone 0). Fee = 200 * 200 / 10_000 = 4; net = 196.
    assert_eq!(s.client.emergency_fast_track(&id), 200);
    assert_eq!(s.token.balance(&treasury), 4);
    assert_eq!(s.token.balance(&s.beneficiary), 196);
    assert_eq!(s.token.balance(&s.client.address), 800);

    // Approving milestone 0 transfers 0 additional fee and 0 additional payout.
    assert_eq!(s.client.approve_milestone(&id, &s.proof()), 200);
    assert_eq!(s.token.balance(&treasury), 4);
    assert_eq!(s.token.balance(&s.beneficiary), 196);
    assert_eq!(s.token.balance(&s.client.address), 800);
}

#[test]
fn emergency_fast_track_and_milestone_zero_total_fee_matches_normal_release() {
    let s = Setup::new();
    let treasury = Address::generate(&s.env);
    s.client.set_platform_fee(&200); // 2%
    s.client.set_treasury(&treasury);

    let id = s.campaign(); // goal 1000, milestones [300, 300, 400]
    let donor = s.donor(1_000);
    s.client.donate(&donor, &id, &1_000);

    // Fast track takes 200: fee = 4, beneficiary net = 196.
    assert_eq!(s.client.emergency_fast_track(&id), 200);
    assert_eq!(s.token.balance(&treasury), 4);
    assert_eq!(s.token.balance(&s.beneficiary), 196);

    // Approving milestone 0 (300) settles remaining 100: fee = 6 - 4 = 2, net = 98.
    assert_eq!(s.client.approve_milestone(&id, &s.proof()), 300);
    assert_eq!(s.token.balance(&treasury), 6);
    assert_eq!(s.token.balance(&s.beneficiary), 294);
    assert_eq!(s.token.balance(&s.client.address), 700);
}
