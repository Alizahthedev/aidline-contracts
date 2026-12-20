use super::*;

#[test]
fn test_view_functions_return_expected_values() {
    let s = Setup::new();

    // Constructor-backed views reflect the addresses passed at registration.
    assert_eq!(s.client.admin(), s.admin);
    assert_eq!(s.client.token(), s.token.address);

    // Campaign counter starts empty and increments once per campaign.
    assert_eq!(s.client.campaign_count(), 0);
    let id = s.campaign();
    assert_eq!(s.client.campaign_count(), 1);

    // Verifier registry: registered verifier is true, unknown address is false.
    assert!(s.client.is_verifier(&s.verifier));
    let stranger = Address::generate(&s.env);
    assert!(!s.client.is_verifier(&stranger));

    // Contribution lookups: zero for non-donors and for unknown campaigns,
    // exact accepted amount after a donation.
    assert_eq!(s.client.contribution_of(&id, &stranger), 0);
    assert_eq!(s.client.contribution_of(&999_999, &stranger), 0);
    let donor = s.donor(500);
    assert_eq!(s.client.contribution_of(&id, &donor), 0);
    assert_eq!(s.client.donate(&donor, &id, &100), 100);
    assert_eq!(s.client.contribution_of(&id, &donor), 100);

    // Optional entity views return None until the entity exists.
    assert!(s.client.get_sponsor_pool(&id, &stranger).is_none());
    assert!(s.client.get_sponsor_pool(&999_999, &stranger).is_none());
    assert!(s.client.get_pledge(&999_999).is_none());
    assert!(s.client.get_verifier_bond(&stranger).is_none());
    assert!(s.client.get_verifier_bond(&s.verifier).is_none());

    // Bond configuration defaults to "no bond required" and "no delay".
    assert_eq!(s.client.bond_requirement(), 0);
    assert_eq!(s.client.bond_withdraw_delay(), 0);
}
